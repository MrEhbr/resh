mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use rstest::rstest;
use support::{resh, write_config};

#[rstest]
#[case::flag_before_subcommand(&["-c", "MISSING", "list"])]
#[case::flag_after_subcommand(&["list", "-c", "MISSING"])]
fn missing_config_file_is_an_error(#[case] args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.toml");
    let args = args.iter().map(|a| if *a == "MISSING" { missing.as_os_str() } else { a.as_ref() });

    resh().args(args).assert().failure().stderr(predicate::str::contains("Failed to load configuration"));
}

#[rstest]
#[case::unknown_key("dir_len = 2\n", "unknown field `dir_len`")]
#[case::unknown_session_key("[[session]]\nname = \"a\"\npath = \"/a\"\nstartup = \"x\"\n", "unknown field `startup`")]
fn invalid_config_is_an_error(#[case] body: &str, #[case] message: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(dir.path(), body);

    resh().arg("-c").arg(&path).arg("list").assert().failure().stderr(predicate::str::contains(message));
}
