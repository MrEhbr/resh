mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use support::resh;

#[test]
fn list_without_rex_on_path_is_an_error() {
    resh().arg("list").assert().failure().stderr(predicate::str::contains("failed to run `rex`"));
}
