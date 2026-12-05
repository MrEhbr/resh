mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use support::resh;

#[test]
fn pick_without_a_terminal_points_to_list_before_calling_rex() {
    resh()
        .arg("pick")
        .assert()
        .failure()
        .stderr(predicate::str::contains("The picker needs a terminal; `resh list` prints the entries as text"));
}
