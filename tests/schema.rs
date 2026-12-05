mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use support::{resh, write_config};

#[test]
fn schema_prints_the_config_schema_even_when_the_config_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let config = write_config(dir.path(), "unknown = 1\n");

    resh()
        .arg("-c")
        .arg(&config)
        .arg("schema")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("{\n").and(predicate::str::contains(r#""title": "Config""#)));
}
