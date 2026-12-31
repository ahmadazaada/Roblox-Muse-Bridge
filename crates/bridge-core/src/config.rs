use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct DependencyPaths {
    pub mcp_launcher: Option<PathBuf>,
    pub cloudflared: Option<PathBuf>,
    pub node: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    Found,
    Missing,
    Invalid,
}

#[derive(Serialize)]
pub struct Preflight {
    pub windows: bool,
    pub mcp_launcher: Check,
    pub cloudflared: Check,
    pub node: Check,
}

impl DependencyPaths {
    pub fn discover() -> Self {
        // Discovery only. A discovered file is not therefore a trusted executable.
        let mcp_launcher = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("Roblox").join("mcp.bat"));
        let on_path = |name: &str| {
            std::env::var_os("PATH").and_then(|p| {
                std::env::split_paths(&p)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(name))
                    .find(|p| check_path(Some(p), &["exe"]) == Check::Found)
            })
        };
        Self {
            mcp_launcher,
            cloudflared: on_path("cloudflared.exe"),
            node: on_path("node.exe"),
        }
    }

    pub fn inspect(&self) -> Preflight {
        Preflight {
            windows: cfg!(windows),
            mcp_launcher: check_path(self.mcp_launcher.as_deref(), &["bat", "cmd"]),
            cloudflared: check_path(self.cloudflared.as_deref(), &["exe"]),
            node: check_path(self.node.as_deref(), &["exe"]),
        }
    }
}

pub fn check_path(path: Option<&Path>, extensions: &[&str]) -> Check {
    let Some(path) = path else {
        return Check::Missing;
    };
    if !path.is_absolute() {
        return Check::Invalid;
    }
    let repr = path.to_string_lossy();
    if repr.starts_with(r"\\") || repr.contains(['\r', '\n', '\0', '"']) {
        return Check::Invalid;
    }
    if !path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|ext| e.eq_ignore_ascii_case(ext)))
    {
        return Check::Invalid;
    }
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => Check::Found,
        Ok(_) => Check::Invalid,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Missing,
        Err(_) => Check::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_and_invalid_extensions_refused() {
        assert_eq!(
            check_path(Some(Path::new("relative.exe")), &["exe"]),
            Check::Invalid
        );
        assert_eq!(check_path(None, &["exe"]), Check::Missing);
        let invalid = std::env::temp_dir().join("bad.txt");
        assert_eq!(check_path(Some(&invalid), &["exe"]), Check::Invalid);
    }
}
