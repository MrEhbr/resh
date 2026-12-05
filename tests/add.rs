mod support;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use rstest::rstest;
use support::{resh, write_config};

#[test]
fn add_appends_a_session_after_the_last_one_and_keeps_comments() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("code/app");
    std::fs::create_dir_all(&project).unwrap();
    let config = write_config(
        home.path(),
        "# mine\n[[session]]\nname = \"notes\"\npath = \"/notes\"\n\n[windows.git]\ncommand = \"lazygit\"\n",
    );

    resh()
        .arg("-c")
        .arg(&config)
        .args(["add", "--command", "nvim {path}", "--window", "git"])
        .arg(&project)
        .env("HOME", home.path().canonicalize().unwrap())
        .assert()
        .success()
        .stdout(format!("Added code/app (~/code/app) to {}\n", config.display()));

    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "# mine\n[[session]]\nname = \"notes\"\npath = \"/notes\"\n\n[[session]]\nname = \"code/app\"\npath = \
         \"~/code/app\"\ncommand = \"nvim {path}\"\nwindows = [\"git\"]\n\n[windows.git]\ncommand = \"lazygit\"\n"
    );
}

#[test]
fn add_creates_the_default_config_for_the_current_directory() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("x/proj");
    std::fs::create_dir_all(&project).unwrap();

    resh()
        .arg("add")
        .current_dir(&project)
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("HOME", "/nonexistent/resh-tests")
        .assert()
        .success();

    let written = std::fs::read_to_string(home.path().join("config/resh/resh.toml")).unwrap();
    let path = project.canonicalize().unwrap();
    assert_eq!(written, format!("[[session]]\nname = \"x/proj\"\npath = \"{}\"\n", path.display()));
}

#[rstest]
#[case::missing_with_create(&["--create"], false, true)]
#[case::existing_with_create(&["--create"], true, true)]
#[case::missing_without_it(&[], false, false)]
fn add_makes_a_missing_directory_only_with_create(#[case] args: &[&str], #[case] exists: bool, #[case] added: bool) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("new/app");
    if exists {
        std::fs::create_dir_all(&dir).unwrap();
    }
    let config = write_config(home.path(), "");

    let assert = resh().arg("-c").arg(&config).arg("add").args(args).arg(&dir).assert();

    if added {
        assert.success();
    } else {
        assert.failure().stderr(predicate::str::contains("does not exist"));
    }
    assert_eq!(dir.is_dir(), added);
    assert_eq!(std::fs::read_to_string(&config).unwrap().contains("name = \"new/app\""), added);
}

#[rstest]
#[case::name_taken(&["--name", "notes"], "free", "`notes` is already configured for /notes")]
#[case::dir_taken(&[], "taken", "`taken` is already configured for")]
#[case::undefined_window(&["--window", "git"], "free", "no [windows.git] is defined")]
fn add_refuses_what_would_clash(#[case] args: &[&str], #[case] dir: &str, #[case] message: &str) {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    ["free", "taken"].iter().for_each(|d| std::fs::create_dir(root.join(d)).unwrap());
    let body = format!(
        "[[session]]\nname = \"notes\"\npath = \"/notes\"\n\n[[session]]\nname = \"taken\"\npath = \"{}\"\n",
        root.join("taken").display()
    );
    let config = write_config(&root, &body);

    resh()
        .arg("-c")
        .arg(&config)
        .arg("add")
        .args(args)
        .arg(root.join(dir))
        .assert()
        .failure()
        .stderr(predicate::str::contains(message));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), body);
}
