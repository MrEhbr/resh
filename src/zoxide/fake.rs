use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use anyhow::Result;

use super::Zoxide;

/// zoxide in memory: a visit ranks a directory first.
#[derive(Debug, Default)]
pub(crate) struct FakeZoxide {
    ranked: RefCell<Vec<PathBuf>>,
}

impl FakeZoxide {
    /// Ranks `dirs`, best first.
    pub(crate) fn ranking(dirs: &[&Path]) -> Self {
        Self { ranked: RefCell::new(dirs.iter().map(|dir| dir.to_path_buf()).collect()) }
    }

    pub(crate) fn ranked_dirs(&self) -> Vec<PathBuf> {
        self.ranked.borrow().clone()
    }
}

impl Zoxide for FakeZoxide {
    fn ranked(&self) -> Result<Vec<PathBuf>> {
        Ok(self.ranked_dirs())
    }

    fn add(&self, dir: &Path) -> Result<()> {
        let mut ranked = self.ranked.borrow_mut();
        ranked.retain(|ranked| ranked != dir);
        ranked.insert(0, dir.to_path_buf());
        Ok(())
    }

    fn remove(&self, dirs: &[&Path]) -> Result<()> {
        self.ranked.borrow_mut().retain(|ranked| !dirs.contains(&ranked.as_path()));
        Ok(())
    }
}
