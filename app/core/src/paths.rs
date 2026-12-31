use std::path::{Path, PathBuf};

use crate::storage::{STATE_BACKUP_FILENAME, STATE_CORRUPT_FILENAME, STATE_FILENAME};

/// Canonical folder name under `%LOCALAPPDATA%`.
pub const DEFAULT_APP_DIR_NAME: &str = "NemDiablo4Companion";

/// Subdirectory under `data_dir` for user-initiated Maxroll profile cache files.
pub const MAXROLL_CACHE_DIR_NAME: &str = "maxroll-cache";

/// Resolved filesystem paths for `Nem Diablo 4 Companion`.
///
/// Strictly isolated to `%LOCALAPPDATA%\NemDiablo4Companion` (or an explicit
/// `--data-dir` override). Never reads or writes Diablo IV install folders or
/// OneDrive directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    /// Construct paths rooted at an explicit `data_dir` (used by `--data-dir` and tests).
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// Resolve runtime paths, honoring an optional `--data-dir` override.
    pub fn resolve_with_override(data_dir_override: Option<PathBuf>) -> Self {
        match data_dir_override {
            Some(dir) => Self::with_data_dir(dir),
            None => Self::resolve_default(),
        }
    }

    /// Resolve default `%LOCALAPPDATA%\NemDiablo4Companion`.
    /// Never call from unit tests; use [`AppPaths::with_data_dir`] with a `TempDir`.
    pub fn resolve_default() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_DATA_HOME"))
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));

        Self {
            data_dir: base.join(DEFAULT_APP_DIR_NAME),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn state_file_path(&self) -> PathBuf {
        self.data_dir.join(STATE_FILENAME)
    }

    pub fn backup_file_path(&self) -> PathBuf {
        self.data_dir.join(STATE_BACKUP_FILENAME)
    }

    pub fn corrupt_file_path(&self) -> PathBuf {
        self.data_dir.join(STATE_CORRUPT_FILENAME)
    }

    pub fn maxroll_cache_dir(&self) -> PathBuf {
        self.data_dir.join(MAXROLL_CACHE_DIR_NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_data_dir_and_override_resolve_expected_files_inside_isolated_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let override_dir = dir.path().join("custom-data");
        let paths = AppPaths::resolve_with_override(Some(override_dir.clone()));

        assert_eq!(paths.data_dir(), override_dir.as_path());
        assert_eq!(paths.state_file_path(), override_dir.join("state.json"));
        assert_eq!(
            paths.backup_file_path(),
            override_dir.join("state.json.bak")
        );
        assert_eq!(
            paths.corrupt_file_path(),
            override_dir.join("state.json.corrupt")
        );
        assert_eq!(
            paths.maxroll_cache_dir(),
            override_dir.join("maxroll-cache")
        );
    }

    #[test]
    fn default_data_dir_ends_with_canonical_app_name() {
        let paths = AppPaths::resolve_default();
        assert_eq!(
            paths.data_dir().file_name().and_then(|s| s.to_str()),
            Some(DEFAULT_APP_DIR_NAME)
        );
    }
}
