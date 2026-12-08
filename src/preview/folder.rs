use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tracing::instrument;

use super::Repo;

/// A directory at `path`: its entries as `(name, is_dir)`, directories first and each group sorted
/// ignoring case, and the git repository holding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub entries: Vec<(String, bool)>,
    pub repo: Option<Repo>,
}

impl Folder {
    #[instrument(level = "debug", name = "folder.read", skip_all)]
    pub fn read(path: &Path) -> Result<Self> {
        let mut entries: Vec<(String, bool)> = std::fs::read_dir(path)
            .with_context(|| format!("Failed to read {}", path.display()))?
            .filter_map(Result::ok)
            .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path().is_dir()))
            .collect();
        entries.sort_by_cached_key(|(name, dir)| (!dir, name.to_lowercase()));
        Ok(Self { path: path.into(), entries, repo: Repo::read(path) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_outside_git_lists_directories_first_then_ignoring_case() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.txt"), "").unwrap();
        std::fs::write(dir.path().join("A.txt"), "").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();

        let folder = Folder::read(dir.path()).unwrap();

        let entries = [("src", true), ("A.txt", false), ("b.txt", false)].map(|(name, dir)| (name.to_owned(), dir));
        assert_eq!(folder.entries, entries);
        assert_eq!(folder.repo, None);
    }
}
