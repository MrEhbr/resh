use std::{fmt, path::Path};

use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;

use crate::ext::PathExt;

/// A glob over directories: `*` matches within one path component and `**` across any number; a
/// leading `~` is the home directory.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub struct Pattern {
    text: String,
    matcher: GlobMatcher,
}

impl Pattern {
    /// Whether `dir` matches the whole pattern.
    ///
    /// ```
    /// # use resh::config::Pattern;
    /// let pattern = Pattern::try_from("/src/*".to_owned()).unwrap();
    /// assert!(pattern.matches("/src/app".as_ref()));
    /// assert!(!pattern.matches("/src/app/lib".as_ref()));
    /// ```
    pub fn matches(&self, dir: &Path) -> bool {
        self.matcher.is_match(dir)
    }

    /// Whether the pattern, `~` expanded, starts at the root.
    pub fn is_absolute(&self) -> bool {
        self.matcher.glob().glob().starts_with('/')
    }
}

impl TryFrom<String> for Pattern {
    type Error = globset::Error;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let expanded = Path::new(&text).expand_home();
        let matcher = GlobBuilder::new(&expanded.to_string_lossy()).literal_separator(true).build()?.compile_matcher();
        Ok(Self { text, matcher })
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

/// The pattern as written.
impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::not_the_root_itself("/w/*", "/w", false)]
    #[case::any_depth("/w/**", "/w/app/lib", true)]
    fn a_pattern_matches_whole_directories(#[case] pattern: &str, #[case] dir: &str, #[case] matches: bool) {
        let pattern = Pattern::try_from(pattern.to_owned()).unwrap();

        assert_eq!(pattern.matches(Path::new(dir)), matches);
    }

    #[test]
    fn a_leading_tilde_is_the_home_directory() {
        let pattern = Pattern::try_from("~/w/*".to_owned()).unwrap();

        assert!(pattern.matches(&std::env::home_dir().unwrap().join("w/app")));
        assert!(pattern.is_absolute());
    }
}
