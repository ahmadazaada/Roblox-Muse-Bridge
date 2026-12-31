//! Pinned Windows x64 release. Downloading and verification never start a tunnel.
use crate::provenance::{VerifiedExecutable, check_components, parse_digest};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::watch;

pub const VERSION: &str = "2026.12.2";
const FILE: &str = "cloudflared-windows-amd64.exe";
const URL: &str = "https://github.com/cloudflare/cloudflared/releases/download/2026.12.2/cloudflared-windows-amd64.exe";
const SHA256: &str = "6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264";
const SIZE: u64 = 56_006_800;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum InstallError {
    Location,
    Download,
    Integrity,
    Cancelled,
    Timeout,
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn verified(path: &Path) -> Result<VerifiedExecutable, InstallError> {
    let digest = parse_digest(SHA256).map_err(|_| InstallError::Integrity)?;
    VerifiedExecutable::verify(path, digest).map_err(|_| InstallError::Integrity)
}

fn client() -> Result<reqwest::Client, InstallError> {
    let redirects = reqwest::redirect::Policy::custom(|attempt| {
        let url = attempt.url();
        if attempt.previous().len() == 1
            && url.scheme() == "https"
            && url.host_str() == Some("release-assets.githubusercontent.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
        {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(redirects)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| InstallError::Download)
}

async fn download(directory: &Path, target: &Path) -> Result<VerifiedExecutable, InstallError> {
    let mut response = client()?
        .get(URL)
        .send()
        .await
        .map_err(|_| InstallError::Download)?;
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|n| n != SIZE)
    {
        return Err(InstallError::Download);
    }
    let temp = directory.join(format!("{}.part", uuid::Uuid::new_v4()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| InstallError::Location)?;
    let guard = Temporary(temp);
    let mut file = file;
    let mut digest = Sha256::new();
    let mut bytes = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|_| InstallError::Download)? {
        bytes += chunk.len() as u64;
        if bytes > SIZE {
            return Err(InstallError::Integrity);
        }
        file.write_all(&chunk).map_err(|_| InstallError::Location)?;
        digest.update(&chunk);
    }
    if bytes != SIZE
        || digest.finalize().as_slice()
            != parse_digest(SHA256).map_err(|_| InstallError::Integrity)?
    {
        return Err(InstallError::Integrity);
    }
    file.sync_all().map_err(|_| InstallError::Location)?;
    drop(file);
    // A hard link publishes without replacing an existing entry. The temporary
    // name is removed by the guard, including on cancellation.
    match std::fs::hard_link(&guard.0, target) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(InstallError::Location),
    }
    verified(target)
}

pub async fn ensure(
    cache: &Path,
    mut cancel: watch::Receiver<bool>,
) -> Result<VerifiedExecutable, InstallError> {
    if *cancel.borrow() {
        return Err(InstallError::Cancelled);
    }
    if !cache.is_absolute() || !cache.is_dir() {
        return Err(InstallError::Location);
    }
    check_components(cache).map_err(|_| InstallError::Location)?;
    let directory = cache.join(format!("cloudflared-{VERSION}"));
    match std::fs::create_dir(&directory) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(InstallError::Location),
    }
    check_components(&directory).map_err(|_| InstallError::Location)?;
    let target = directory.join(FILE);
    if target.try_exists().map_err(|_| InstallError::Location)? {
        return verified(&target);
    }
    tokio::select! {
        biased;
        _=cancel.changed()=>Err(InstallError::Cancelled),
        result=tokio::time::timeout(Duration::from_secs(100),download(&directory,&target))=>result.unwrap_or(Err(InstallError::Timeout)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn rejects_untrusted_cache_and_pre_cancel() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join(format!("cloudflared-{VERSION}"));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        std::fs::write(&path, b"invalid").unwrap();
        let (sender, rx) = watch::channel(false);
        assert_eq!(
            ensure(&root, rx.clone()).await.err(),
            Some(InstallError::Integrity)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"invalid");
        sender.send(true).unwrap();
        assert_eq!(ensure(&root, rx).await.err(), Some(InstallError::Cancelled));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
