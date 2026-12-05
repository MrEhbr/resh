//! Helpers shared by the CLI tests.
#![allow(dead_code, reason = "each test binary uses a subset of the helpers")]

use std::{
    fs::File,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use tempfile::TempDir;

/// `resh` without the developer's config, log, Rex pane or Rex app choice, and with no `rex` or
/// `zoxide` to run.
pub(crate) fn resh() -> Command {
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("resh"));
    cmd.env("XDG_CONFIG_HOME", "/nonexistent/resh-tests")
        .env("XDG_STATE_HOME", std::env::temp_dir().join("resh-tests"))
        .env("PATH", "/nonexistent/resh-tests")
        .env_remove("REX_BLOCK")
        .env_remove("REX_CLIENT");
    cmd
}

pub(crate) fn write_config(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("resh.toml");
    std::fs::write(&path, body).unwrap();
    path
}

/// A private Rex server on a socket in its own directory, stopped on drop.
#[derive(Debug)]
pub(crate) struct RexServer {
    dir: TempDir,
    child: Child,
}

impl RexServer {
    /// Starts a server from the `rex` on `PATH`.
    pub(crate) fn start() -> Self {
        let rex = std::env::var_os("PATH")
            .and_then(|path| std::env::split_paths(&path).map(|dir| dir.join("rex")).find(|bin| bin.is_file()))
            .expect("`rex` is on PATH");
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        std::os::unix::fs::symlink(&rex, dir.path().join("bin/rex")).unwrap();
        let log = File::create(dir.path().join("server.log")).unwrap();
        let mut server = Command::new(&rex);
        server
            .args(["server", "run", "--restore=false", "--config", "/dev/null", "--listen"])
            .arg(socket_url(dir.path()))
            .arg("--state-dir")
            .arg(dir.path().join("state"))
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log);
        let mut server = Self { child: isolate(&mut server, dir.path()).spawn().unwrap(), dir };
        server.wait_until_ready();
        server
    }

    fn wait_until_ready(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.rex().arg("ls").output().unwrap().status.success() {
            let exited = self.child.try_wait().unwrap();
            if exited.is_some() || Instant::now() > deadline {
                let log = std::fs::read_to_string(self.dir.path().join("server.log")).unwrap_or_default();
                panic!("rex server not ready ({exited:?}):\n{log}");
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// [`resh`] reaching only this server, with this server's `rex` as the only program on `PATH`.
    pub(crate) fn resh(&self) -> Command {
        let mut cmd = resh();
        isolate(&mut cmd, self.dir.path()).env("PATH", self.dir.path().join("bin"));
        cmd
    }

    /// `rex` reaching only this server.
    pub(crate) fn rex(&self) -> Command {
        let mut cmd = Command::new(self.dir.path().join("bin/rex"));
        cmd.arg("--autostart=false");
        isolate(&mut cmd, self.dir.path()).env("PATH", self.dir.path().join("bin"));
        cmd
    }

    /// The reply to the control API `method` called with `args`.
    pub(crate) fn call(&self, method: &str, args: &Value) -> Value {
        let output = self.rex().args(["api", "call", method, &args.to_string()]).output().unwrap();
        assert!(output.status.success(), "rex {method}: {}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

impl Drop for RexServer {
    fn drop(&mut self) {
        let _ = self.rex().args(["server", "stop"]).output();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn socket_url(dir: &Path) -> String {
    format!("unix://{}", dir.join("s.sock").display())
}

/// `cmd` pointed at the server of `dir`, outside any Rex pane, session or app.
fn isolate<'a>(cmd: &'a mut Command, dir: &Path) -> &'a mut Command {
    cmd.env("REX_SERVER", socket_url(dir)).env_remove("REX_BLOCK").env_remove("REX_SESSION").env_remove("REX_CLIENT")
}
