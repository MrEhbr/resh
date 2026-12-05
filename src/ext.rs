//! Extension traits on std types: [`PathExt`] writes the home directory as `~`, resolves
//! directories typed by the user and names a directory; [`StrExt`] cleans text for drawing.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

pub trait PathExt {
    /// The path with the home directory written as `~`.
    ///
    /// ```
    /// # use resh::ext::PathExt;
    /// let home = std::env::home_dir().unwrap();
    /// assert_eq!(home.join("src").contract_home(), "~/src");
    /// ```
    fn contract_home(&self) -> String;

    /// The path with a leading `~` component replaced by the home directory.
    ///
    /// ```
    /// # use std::path::Path;
    /// # use resh::ext::PathExt;
    /// let home = std::env::home_dir().unwrap();
    /// assert_eq!(Path::new("~/src").expand_home(), home.join("src"));
    /// ```
    fn expand_home(&self) -> PathBuf;

    /// The path as an existing absolute directory, with `~` expanded and a relative path taken
    /// from the working directory.
    fn resolve_dir(&self) -> Result<PathBuf>;

    /// Names of the directory, shortest first: its last `dir_length` components joined with `/`,
    /// then one more component at a time, stopping below the home directory; `~` for the home
    /// directory and `/` for the root.
    ///
    /// ```
    /// # use std::path::Path;
    /// # use resh::ext::PathExt;
    /// assert_eq!(Path::new("/Users/me/rag").short_names(2), ["me/rag", "Users/me/rag"]);
    /// ```
    fn short_names(&self, dir_length: usize) -> Vec<String>;

    /// The shortest of [`PathExt::short_names`] that is not `taken`, else the full path.
    fn free_name(&self, dir_length: usize, taken: impl Fn(&str) -> bool) -> String;
}

impl PathExt for Path {
    fn contract_home(&self) -> String {
        match std::env::home_dir().and_then(|home| self.strip_prefix(home).ok().map(Path::to_path_buf)) {
            Some(rest) if rest.as_os_str().is_empty() => "~".into(),
            Some(rest) => format!("~/{}", rest.display()),
            None => self.display().to_string(),
        }
    }

    fn expand_home(&self) -> PathBuf {
        match (self.strip_prefix("~"), std::env::home_dir()) {
            (Ok(rest), Some(home)) => home.join(rest),
            _ => self.to_path_buf(),
        }
    }

    fn resolve_dir(&self) -> Result<PathBuf> {
        let dir = self.expand_home().canonicalize().with_context(|| format!("{} does not exist", self.display()))?;
        ensure!(dir.is_dir(), "{} is not a directory", dir.display());
        Ok(dir)
    }

    fn short_names(&self, dir_length: usize) -> Vec<String> {
        let (rest, top) = match std::env::home_dir().and_then(|home| self.strip_prefix(home).ok()) {
            Some(rest) => (rest, "~"),
            None => (self, "/"),
        };
        let parts: Vec<_> = rest.iter().filter(|c| *c != "/").map(|c| c.to_string_lossy()).collect();
        if parts.is_empty() {
            return vec![top.into()];
        }
        (dir_length.min(parts.len())..=parts.len()).map(|n| parts[parts.len() - n..].join("/")).collect()
    }

    fn free_name(&self, dir_length: usize, taken: impl Fn(&str) -> bool) -> String {
        self.short_names(dir_length).into_iter().find(|name| !taken(name)).unwrap_or_else(|| self.display().to_string())
    }
}

/// Text cleanup for drawing text that came from outside resh.
pub trait StrExt {
    fn without_controls(&self) -> String;
}

impl StrExt for str {
    fn without_controls(&self) -> String {
        self.chars().filter(|c| !c.is_control()).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rstest::rstest;

    use super::{PathExt, StrExt};

    #[rstest]
    #[case::missing("/nonexistent/resh-tests")]
    #[case::file("/etc/hosts")]
    fn resolve_dir_refuses_what_is_not_a_directory(#[case] raw: &str) {
        assert!(Path::new(raw).resolve_dir().is_err());
    }

    #[rstest]
    #[case::one_component("/Users/me/rag", 1, &["rag", "me/rag", "Users/me/rag"])]
    #[case::more_than_available("/tmp", 3, &["tmp"])]
    #[case::root("/", 2, &["/"])]
    fn short_names_grow_from_the_last_components(
        #[case] dir: &str,
        #[case] dir_length: usize,
        #[case] expected: &[&str],
    ) {
        assert_eq!(Path::new(dir).short_names(dir_length), expected);
    }

    #[rstest]
    #[case::home_itself("", &["~"])]
    #[case::in_home("Projects", &["Projects"])]
    #[case::two_down("Projects/rag", &["Projects/rag"])]
    #[case::three_down("Projects/nix/config", &["nix/config", "Projects/nix/config"])]
    fn short_names_stop_below_the_home_directory(#[case] in_home: &str, #[case] expected: &[&str]) {
        let dir = std::env::home_dir().unwrap().join(in_home);

        assert_eq!(dir.short_names(2), expected);
    }

    #[test]
    fn control_characters_are_dropped() {
        assert_eq!("a\x1b[31mb\nc\td".without_controls(), "a[31mbcd");
    }
}
