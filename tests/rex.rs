//! `resh` against a private Rex server; ignored unless `rex` was on `PATH` at build time.

mod support;

use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use assert_cmd::prelude::*;
use predicates::prelude::*;
use rstest::rstest;
use serde_json::{Value, json};
use support::{RexServer, write_config};

/// What `resh list --format json` prints.
fn listed(mut resh: Command) -> Value {
    let assert = resh.args(["list", "--format", "json"]).assert().success();
    serde_json::from_slice(&assert.get_output().stdout).unwrap()
}

/// The working directory of the terminal `block`'s foreground process once it is `expected`, or
/// the last one seen within 5 seconds.
fn cwd_once_settled(server: &RexServer, session: &Value, block: &Value, expected: &Path) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let process = server
            .call("com.superlogical.terminal.process", &json!({"session_id": session, "block_id": block, "args": {}}));
        let cwd = process["foreground"]["cwd"].clone();
        if cwd == expected.to_str().unwrap() || Instant::now() > deadline {
            return cwd;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[cfg_attr(not(rex_on_path), ignore = "rex is not on PATH")]
fn list_shows_a_session_running_on_the_server() {
    let server = RexServer::start();
    let created = server.rex().args(["new", "probe", "--json"]).output().unwrap();
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
    let id = serde_json::from_slice::<Value>(&created.stdout).unwrap()["session_id"].clone();

    assert_eq!(
        listed(server.resh()),
        json!([{"name": "probe", "source": "rex", "status": "running", "session_id": id, "path": null}])
    );
}

#[test]
#[cfg_attr(not(rex_on_path), ignore = "rex is not on PATH")]
fn connect_creates_a_configured_session_with_its_tabs_then_fails_to_switch_without_an_app() {
    let server = RexServer::start();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let tab = root.join("tab");
    std::fs::create_dir(&tab).unwrap();
    let config = write_config(
        &root,
        &format!(
            "[[session]]\nname = \"proj\"\npath = \"{}\"\ncommand = \"true\"\nwindows = [\"x\"]\n\n\
             [windows.x]\npath = \"{}\"\ncommand = \"true\"\n",
            root.display(),
            tab.display()
        ),
    );

    server
        .resh()
        .arg("-c")
        .arg(&config)
        .args(["connect", "proj"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no Rex app is connected"));

    let sessions = server.call("session.list", &json!({}));
    let [session] = sessions["sessions"].as_array().unwrap().as_slice() else { panic!("one session: {sessions}") };
    assert_eq!(session["label"], "proj");
    let id = &session["session_id"];
    let view = server.call("session.view", &json!({"session_id": id}));
    let windows = view["windows"].as_array().unwrap();
    assert_eq!(windows.iter().skip(1).map(|w| &w["label"]).collect::<Vec<_>>(), ["x"]);
    assert_eq!(view["active_window_id"], windows[0]["window_id"]);
    for (window, dir) in windows.iter().zip([&root, &tab]) {
        assert_eq!(cwd_once_settled(&server, id, &window["focused_block_id"], dir), dir.to_str().unwrap());
    }

    let mut resh = server.resh();
    resh.arg("-c").arg(&config);
    let listed = listed(resh);
    let proj = listed.as_array().unwrap().iter().find(|entry| entry["name"] == "proj").unwrap();
    assert_eq!((&proj["source"], &proj["status"], &proj["session_id"]), (&json!("config"), &json!("running"), id));
}

#[rstest]
#[case::outside_rex(None)]
#[case::inside_a_pane_of_another_server(Some("block:01a252c4-f58c-7655-bf33-3cff80d7dc96"))]
#[cfg_attr(not(rex_on_path), ignore = "rex is not on PATH")]
fn list_on_a_server_without_sessions_is_empty(#[case] rex_block: Option<&str>) {
    let server = RexServer::start();
    let mut resh = server.resh();
    if let Some(block) = rex_block {
        resh.env("REX_BLOCK", block);
    }

    assert_eq!(listed(resh), json!([]));
}

#[test]
#[cfg_attr(not(rex_on_path), ignore = "rex is not on PATH")]
fn kill_ends_a_session_on_the_server() {
    let server = RexServer::start();
    server.rex().args(["new", "victim"]).assert().success();

    server.resh().args(["kill", "victim"]).assert().success();

    assert_eq!(server.call("session.list", &json!({}))["sessions"], json!([]));
}

#[rstest]
#[case::its_screen("echo resh-marker; sleep 60", "resh-marker")]
#[case::the_end_of_output_longer_than_one_read("seq -f %0100g 20000; echo resh-end; sleep 60", "resh-end")]
#[cfg_attr(not(rex_on_path), ignore = "rex is not on PATH")]
fn preview_of_a_running_session_shows(#[case] script: &str, #[case] expected: &str) {
    let server = RexServer::start();
    server.rex().args(["new", "shown", "--", "sh", "-c", script]).assert().success();

    let preview = preview_once_showing(&server, "shown", expected);

    assert!(preview.contains(expected), "{preview}");
    assert!(preview.lines().next().unwrap().contains("shown"), "{preview}");
}

/// What `resh preview name` prints once it shows `expected`, or the last print within 5 seconds.
fn preview_once_showing(server: &RexServer, name: &str, expected: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let output = server.resh().args(["preview", name]).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let preview = String::from_utf8(output.stdout).unwrap();
        if preview.contains(expected) || Instant::now() > deadline {
            return preview;
        }
        thread::sleep(Duration::from_millis(50));
    }
}
