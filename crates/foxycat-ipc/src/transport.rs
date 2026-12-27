//! Session-local runtime directory and socket path helpers (`SPEC-COMMON-001` FR-COMMON-008).

use std::fmt;
use std::path::{Path, PathBuf};

const FOXYCAT_RUNTIME_SUBDIR: &str = "foxycat";
const SOCKET_FILE_NAME: &str = "wm.sock";

/// Errors resolving `$XDG_RUNTIME_DIR`.
#[derive(Debug)]
pub enum RuntimeDirError {
    /// `XDG_RUNTIME_DIR` is not set at all.
    Unset,
    /// `XDG_RUNTIME_DIR` is set to an empty string.
    Empty,
    /// `XDG_RUNTIME_DIR` is not an absolute path.
    NotAbsolute(PathBuf),
    /// `XDG_RUNTIME_DIR` exists but is not a directory.
    NotDirectory(PathBuf),
    /// `XDG_RUNTIME_DIR` could not be inspected or does not exist.
    Unusable { path: PathBuf, reason: String },
}

impl fmt::Display for RuntimeDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuntimeDirError::Unset => f.write_str("XDG_RUNTIME_DIR is not set"),
            RuntimeDirError::Empty => f.write_str("XDG_RUNTIME_DIR is empty"),
            RuntimeDirError::NotAbsolute(path) => {
                write!(
                    f,
                    "XDG_RUNTIME_DIR is not an absolute path: {}",
                    path.display()
                )
            }
            RuntimeDirError::NotDirectory(path) => {
                write!(f, "XDG_RUNTIME_DIR is not a directory: {}", path.display())
            }
            RuntimeDirError::Unusable { path, reason } => {
                write!(
                    f,
                    "XDG_RUNTIME_DIR is unusable ({}): {reason}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for RuntimeDirError {}

/// Resolves `$XDG_RUNTIME_DIR` without any fallback to shared or world-writable
/// locations (FR-COMMON-008).
pub fn runtime_dir_from_env() -> Result<PathBuf, RuntimeDirError> {
    let Some(value) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return Err(RuntimeDirError::Unset);
    };
    if value.is_empty() {
        return Err(RuntimeDirError::Empty);
    }
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(RuntimeDirError::NotAbsolute(path));
    }
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Ok(path),
        Ok(_) => Err(RuntimeDirError::NotDirectory(path)),
        Err(error) => Err(RuntimeDirError::Unusable {
            path,
            reason: error.to_string(),
        }),
    }
}

/// Standard IPC socket path under the session runtime directory:
/// `<runtime_dir>/foxycat/wm.sock`.
pub fn socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir
        .join(FOXYCAT_RUNTIME_SUBDIR)
        .join(SOCKET_FILE_NAME)
}

/// Subdirectory name created under the runtime directory.
pub const fn runtime_subdir_name() -> &'static str {
    FOXYCAT_RUNTIME_SUBDIR
}

/// Socket file name inside the runtime subdirectory.
pub const fn socket_file_name() -> &'static str {
    SOCKET_FILE_NAME
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_path_is_under_foxycat_subdir() {
        let path = socket_path(Path::new("/run/user/1000"));
        assert_eq!(path, Path::new("/run/user/1000/foxycat/wm.sock"));
    }
}
