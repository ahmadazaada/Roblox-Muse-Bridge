//! Explicit, independently obtained SHA-256 allowlist. Discovery is not trust.
//! This module does not download or execute binaries.
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_TREE: u64 = 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
pub const GATEWAY_VERSION: &str = "4.5.0";

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ProvenanceError {
    InvalidPath,
    InvalidManifest,
    Unavailable,
    ReparsePoint,
    Oversized,
    DigestMismatch,
    UnlistedEntry,
    MissingEntry,
    UnsupportedGateway,
}

pub type Digest256 = [u8; 32];

pub fn parse_digest(hex: &str) -> Result<Digest256, ProvenanceError> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ProvenanceError::InvalidManifest);
    }
    let mut result = [0; 32];
    for (i, pair) in hex.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(pair).map_err(|_| ProvenanceError::InvalidManifest)?;
        result[i] = u8::from_str_radix(s, 16).map_err(|_| ProvenanceError::InvalidManifest)?;
    }
    Ok(result)
}

fn is_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT includes symlinks and junctions.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub(crate) fn check_components(path: &Path) -> Result<(), ProvenanceError> {
    if !path.is_absolute() {
        return Err(ProvenanceError::InvalidPath);
    }
    let raw = path.to_string_lossy();
    // Reject UNC/device paths, ADS, newline and quotes. On Windows the first two
    // characters may contain the drive colon; no other colon is allowed.
    if raw.starts_with(r"\\")
        || raw.contains(['\0', '\r', '\n', '"'])
        || (cfg!(windows) && raw.get(2..).is_none_or(|s| s.contains(':')))
    {
        return Err(ProvenanceError::InvalidPath);
    }
    let mut prefix = PathBuf::new();
    for component in path.components() {
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err(ProvenanceError::InvalidPath);
        }
        prefix.push(component);
        if !matches!(component, Component::Prefix(_) | Component::RootDir) {
            let meta = fs::symlink_metadata(&prefix).map_err(|_| ProvenanceError::Unavailable)?;
            if is_reparse(&meta) {
                return Err(ProvenanceError::ReparsePoint);
            }
        }
    }
    Ok(())
}

fn open_verified_candidate(path: &Path) -> Result<File, ProvenanceError> {
    check_components(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Only share read. Holding the returned handle prevents ordinary writes
        // or deletion of this file while an owned process is using it.
        options.share_mode(1);
    }
    let file = options
        .open(path)
        .map_err(|_| ProvenanceError::Unavailable)?;
    let meta = file.metadata().map_err(|_| ProvenanceError::Unavailable)?;
    if !meta.is_file() || is_reparse(&meta) {
        return Err(ProvenanceError::InvalidPath);
    }
    if meta.len() > MAX_FILE {
        return Err(ProvenanceError::Oversized);
    }
    Ok(file)
}

fn hash_reader(mut reader: impl Read) -> Result<(Digest256, u64), ProvenanceError> {
    let mut hash = Sha256::new();
    let mut buf = [0; 32 * 1024];
    let mut total = 0u64;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ProvenanceError::Unavailable),
        };
        if n == 0 {
            return Ok((hash.finalize().into(), total));
        }
        total = total
            .checked_add(n as u64)
            .ok_or(ProvenanceError::Oversized)?;
        if total > MAX_FILE {
            return Err(ProvenanceError::Oversized);
        }
        hash.update(&buf[..n]);
    }
}

/// Opaque proof of byte match to caller-supplied, independently trusted hash.
/// It is not proof of Authenticode identity, trust in the publisher, or a sandbox.
pub struct VerifiedExecutable {
    path: PathBuf,
    _file: File,
}

impl VerifiedExecutable {
    pub fn verify(path: &Path, expected: Digest256) -> Result<Self, ProvenanceError> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err(ProvenanceError::InvalidPath);
        }
        let file = open_verified_candidate(path)?;
        if hash_reader(&file)?.0 != expected {
            return Err(ProvenanceError::DigestMismatch);
        }
        Ok(Self {
            path: path.to_owned(),
            _file: file,
        })
    }

    #[cfg(windows)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
    #[cfg(not(windows))]
    pub fn file_name_only(&self) -> Option<&std::ffi::OsStr> {
        self.path.file_name()
    }
}

/// An offline inventory from a separately reviewed release. Every file must
/// match: checking package.json or a lockfile alone does not verify Node code.
/// The caller must retain an immutable staging directory and recheck at launch.
/// This is intentionally not a runnable sidecar or install mechanism.
pub struct InventoryEntry {
    pub relative_path: String,
    pub sha256: Digest256,
}

fn valid_relative(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && !value.contains(['\\', ':', '\0', '\r', '\n', '"'])
        && value.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.ends_with(['.', ' '])
        })
}

/// Strict complete-tree match with bounded total file count/bytes.
/// Expects the bundle root to contain node_modules/supergateway/package.json.
pub fn verify_bundle(root: &Path, entries: &[InventoryEntry]) -> Result<(), ProvenanceError> {
    check_components(root)?;
    if !root.is_dir() || entries.is_empty() || entries.len() > MAX_ENTRIES {
        return Err(ProvenanceError::InvalidManifest);
    }
    let mut expected = BTreeMap::new();
    let mut casefold = BTreeSet::new();
    for e in entries {
        if !valid_relative(&e.relative_path)
            || !casefold.insert(e.relative_path.to_ascii_lowercase())
            || expected
                .insert(e.relative_path.as_str(), e.sha256)
                .is_some()
        {
            return Err(ProvenanceError::InvalidManifest);
        }
    }
    let mut dirs = vec![root.to_owned()];
    let mut visited = 0usize;
    let mut size = 0u64;
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).map_err(|_| ProvenanceError::Unavailable)? {
            let entry = entry.map_err(|_| ProvenanceError::Unavailable)?;
            visited += 1;
            if visited > MAX_ENTRIES {
                return Err(ProvenanceError::Oversized);
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|_| ProvenanceError::Unavailable)?;
            if is_reparse(&meta) {
                return Err(ProvenanceError::ReparsePoint);
            }
            if meta.is_dir() {
                dirs.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| ProvenanceError::InvalidPath)?;
            let parts: Option<Vec<_>> = relative
                .components()
                .map(|c| c.as_os_str().to_str())
                .collect();
            let relative = parts.ok_or(ProvenanceError::InvalidPath)?.join("/");
            let digest = expected
                .remove(relative.as_str())
                .ok_or(ProvenanceError::UnlistedEntry)?;
            let (actual, bytes) = hash_reader(open_verified_candidate(&path)?)?;
            size = size.checked_add(bytes).ok_or(ProvenanceError::Oversized)?;
            if size > MAX_TREE {
                return Err(ProvenanceError::Oversized);
            }
            if actual != digest {
                return Err(ProvenanceError::DigestMismatch);
            }
        }
    }
    if !expected.is_empty() {
        return Err(ProvenanceError::MissingEntry);
    }

    // The package file and executable entry must also be in the manifest.
    const PACKAGE: &str = "node_modules/supergateway/package.json";
    const ENTRY: &str = "node_modules/supergateway/dist/index.js";
    if !entries.iter().any(|e| e.relative_path == PACKAGE)
        || !entries.iter().any(|e| e.relative_path == ENTRY)
    {
        return Err(ProvenanceError::UnsupportedGateway);
    }
    let mut file = open_verified_candidate(&root.join(PACKAGE))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(64 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ProvenanceError::Unavailable)?;
    if bytes.len() > 64 * 1024 {
        return Err(ProvenanceError::Oversized);
    }
    let want = entries
        .iter()
        .find(|e| e.relative_path == PACKAGE)
        .unwrap()
        .sha256;
    let actual: Digest256 = Sha256::digest(&bytes).into();
    if actual != want {
        return Err(ProvenanceError::DigestMismatch);
    }
    let doc: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| ProvenanceError::UnsupportedGateway)?;
    if doc.get("name").and_then(|v| v.as_str()) != Some("supergateway")
        || doc.get("version").and_then(|v| v.as_str()) != Some(GATEWAY_VERSION)
    {
        return Err(ProvenanceError::UnsupportedGateway);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let mut rand = [0u8; 16];
            getrandom::fill(&mut rand).unwrap();
            let dir =
                std::env::temp_dir().join(format!("rmb-test-{:032x}", u128::from_ne_bytes(rand)));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn write(&self, relative: &str, bytes: &[u8]) -> InventoryEntry {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
            InventoryEntry {
                relative_path: relative.into(),
                sha256: Sha256::digest(bytes).into(),
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn explicit_digest_and_binary_match() {
        let dir = Fixture::new();
        let entry = dir.write("fixture.exe", b"not a real executable");
        assert!(VerifiedExecutable::verify(&dir.0.join("fixture.exe"), entry.sha256).is_ok());
        assert!(matches!(
            VerifiedExecutable::verify(&dir.0.join("fixture.exe"), [0; 32]),
            Err(ProvenanceError::DigestMismatch)
        ));
        assert!(parse_digest(&"a".repeat(64)).is_ok());
        assert!(parse_digest(&"z".repeat(64)).is_err());
        assert!(!valid_relative("../evil"));
        assert!(!valid_relative("dir/file:stream"));
    }
    #[test]
    fn complete_bundle_requires_pinned_version_and_every_file() {
        let dir = Fixture::new();
        let a = dir.write(
            "node_modules/supergateway/package.json",
            br#"{"name":"supergateway","version":"4.5.0"}"#,
        );
        let b = dir.write("node_modules/supergateway/dist/index.js", b"// fixture");
        let mut entries = vec![a, b];
        assert_eq!(verify_bundle(&dir.0, &entries), Ok(()));
        let hidden = dir.write("node_modules/extra.js", b"extra");
        assert_eq!(
            verify_bundle(&dir.0, &entries),
            Err(ProvenanceError::UnlistedEntry)
        );
        entries.push(hidden);
        assert_eq!(verify_bundle(&dir.0, &entries), Ok(()));
        fs::write(dir.0.join(&entries[2].relative_path), b"changed").unwrap();
        assert_eq!(
            verify_bundle(&dir.0, &entries),
            Err(ProvenanceError::DigestMismatch)
        );
    }
    #[test]
    fn rejects_wrong_version_even_with_correct_digest() {
        let dir = Fixture::new();
        let a = dir.write(
            "node_modules/supergateway/package.json",
            br#"{"name":"supergateway","version":"4.6.0"}"#,
        );
        let b = dir.write("node_modules/supergateway/dist/index.js", b"// fixture");
        assert_eq!(
            verify_bundle(&dir.0, &[a, b]),
            Err(ProvenanceError::UnsupportedGateway)
        );
    }
}
