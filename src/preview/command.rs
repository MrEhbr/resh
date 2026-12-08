//! The preview command, run in its own process group with a timeout.

use std::{
    io::Read,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use anyhow::{Result, bail};
use rustix::process::{Pid, Signal, kill_process_group};
use tracing::instrument;

/// Bytes of preview output kept; the rest is dropped.
const MAX_OUTPUT: u64 = 1 << 20;

/// How long a killed preview's output may take to arrive.
const READ_GRACE: Duration = Duration::from_millis(100);

/// Stdout of `command`, at most [`MAX_OUTPUT`] bytes. After `timeout` it kills the process group and
/// returns what it printed, marked as timed out, or fails if it printed nothing.
#[instrument(level = "debug", name = "preview.command", skip_all)]
pub(super) fn run(mut command: Command, timeout: Duration) -> Result<String> {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn()?;
    let group = Pid::from_child(&child);
    let stdout = child.stdout.take().expect("stdout is piped");
    let (done, output) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = done.send(stdout.take(MAX_OUTPUT).read_to_end(&mut buf).map(|_| buf));
    });

    let result = output.recv_timeout(timeout);
    let _ = kill_process_group(group, Signal::KILL);
    child.wait()?;
    match result {
        Ok(buf) => Ok(String::from_utf8_lossy(&buf?).into_owned()),
        Err(RecvTimeoutError::Timeout) => match output.recv_timeout(READ_GRACE) {
            Ok(Ok(buf)) if !buf.is_empty() => {
                Ok(format!("{}[timed out after {timeout:?}]", String::from_utf8_lossy(&buf)))
            },
            _ => bail!("timed out after {timeout:?}"),
        },
        Err(RecvTimeoutError::Disconnected) => bail!("preview reader stopped"),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Instant};

    use rstest::rstest;

    use super::*;

    fn sh(script: &str, dir: &Path) -> Command {
        let mut sh = Command::new("sh");
        sh.args(["-c", script]).current_dir(dir);
        sh
    }

    fn eventually(done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(1);
        while !done() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        done()
    }

    /// Whether the process whose id is in `pid_file` exits within a second.
    fn exits(pid_file: &Path) -> bool {
        let pid = std::fs::read_to_string(pid_file).unwrap();
        eventually(|| !Command::new("kill").args(["-0", pid.trim()]).status().unwrap().success())
    }

    #[rstest]
    #[case::plain("sleep 5")]
    #[case::background_child("sleep 5 &")]
    fn slow_command_and_its_children_are_stopped_at_the_timeout(#[case] script: &str) {
        let dir = tempfile::tempdir().unwrap();

        let started = Instant::now();
        let error = run(sh(script, dir.path()), Duration::from_millis(100)).unwrap_err();

        assert!(error.to_string().contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn output_before_a_timeout_is_kept() {
        let out = run(sh("echo partial; sleep 5", Path::new("/")), Duration::from_millis(200)).unwrap();

        assert_eq!(out, "partial\n[timed out after 200ms]");
    }

    #[test]
    fn endless_output_is_cut_at_the_limit() {
        let out = run(sh("yes", Path::new("/")), Duration::from_secs(5)).unwrap();

        assert_eq!(out.len() as u64, MAX_OUTPUT);
    }

    #[test]
    fn timeout_kills_the_commands_children() {
        let dir = tempfile::tempdir().unwrap();
        let script = "sleep 5 & echo $! > child.pid; wait";

        run(sh(script, dir.path()), Duration::from_millis(200)).unwrap_err();

        assert!(exits(&dir.path().join("child.pid")));
    }

    #[test]
    fn children_are_killed_after_a_normal_finish() {
        let dir = tempfile::tempdir().unwrap();
        let script = "sleep 5 >/dev/null & echo $! > child.pid; echo done";

        assert_eq!(run(sh(script, dir.path()), Duration::from_secs(5)).unwrap(), "done\n");
        assert!(exits(&dir.path().join("child.pid")));
    }
}
