use std::{fmt, path::Path, sync::LazyLock};

use aho_corasick::AhoCorasick;
use schemars::JsonSchema;
use serde::Deserialize;
use shlex::Quoter;

/// `{path}` and `{name}`, in the order `render` passes their values.
static PLACEHOLDERS: LazyLock<AhoCorasick> =
    LazyLock::new(|| AhoCorasick::new(["{path}", "{name}"]).expect("two literal patterns build"));

/// A shell command with `{path}` and `{name}` placeholders.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Template(String);

impl Template {
    pub fn new(command: impl Into<String>) -> Self {
        Self(command.into())
    }

    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }

    /// Replaces each placeholder with its value, shell-quoted unless it is a plain word; a leading
    /// `~` path component stays unquoted.
    ///
    /// ```
    /// # use resh::config::Template;
    /// let template = Template::new("nvim {path}");
    /// assert_eq!(template.render("/src/my app".as_ref(), "app"), "nvim '/src/my app'");
    /// assert_eq!(template.render("~/my app".as_ref(), "app"), "nvim ~/'my app'");
    /// ```
    pub fn render(&self, path: &Path, name: &str) -> String {
        let quoter = Quoter::new().allow_nul(true);
        let quote = |v: &str| quoter.quote(v).expect("a quoter allowing NUL never fails").into_owned();
        let path = match path.strip_prefix("~") {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Ok(rest) => format!("~/{}", quote(&rest.to_string_lossy())),
            Err(_) => quote(&path.to_string_lossy()),
        };
        PLACEHOLDERS.replace_all(&self.0, &[path, quote(name)])
    }
}

/// The command as written, placeholders included.
impl fmt::Display for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::both_placeholders(
        "cd {path} && echo {name}",
        "/src/app",
        "Projects/app",
        "cd /src/app && echo Projects/app"
    )]
    #[case::quote_is_escaped("echo {name}", "/a", "it's", r#"echo "it's""#)]
    #[case::tilde_is_quoted("ls {path}", "~x", "x", "ls '~x'")]
    #[case::home_stays_unquoted("ls {path}", "~", "x", "ls ~")]
    #[case::home_prefix_stays_unquoted("ls {path}", "~/a b", "x", "ls ~/'a b'")]
    #[case::empty_value_is_quoted("echo {name}", "/a", "", "echo ''")]
    #[case::nul_passes_through("echo {name}", "/a", "a\0b", "echo 'a\0b'")]
    #[case::values_are_not_rescanned("echo {path}", "/{name}", "n", "echo '/{name}'")]
    #[case::other_braces_stay("awk '{print}' {path}", "/a", "x", "awk '{print}' /a")]
    fn render_fills_placeholders_in_one_pass(
        #[case] template: &str,
        #[case] path: &str,
        #[case] name: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(Template::new(template).render(Path::new(path), name), expected);
    }

    #[rstest]
    #[case::whitespace("  ", true)]
    #[case::command("nvim", false)]
    fn blank_means_whitespace_only(#[case] template: &str, #[case] blank: bool) {
        assert_eq!(Template::new(template).is_blank(), blank);
    }
}
