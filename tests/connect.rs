mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use support::resh;

#[test]
fn connect_completes_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("app")).unwrap();

    resh()
        .env("COMPLETE", "fish")
        .args(["--", "resh", "connect"])
        .arg(root.join("ap"))
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("{}/", root.join("app").display())));
}
