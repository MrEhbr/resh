use std::{ffi::OsStr, path::Path};

use anyhow::{Context, Result};
use clap::Parser;
use clap_complete::engine::{ArgValueCompleter, CompletionCandidate, PathCompleter, ValueCompleter};
use tracing::instrument;

use crate::{
    config::Config,
    ext::PathExt,
    session::{Session, Sessions},
    zoxide,
};

#[derive(Debug, Parser)]
pub struct Args {
    /// Session name, as `resh list` prints it, or a directory; a directory in a git repository
    /// opens the repository's root
    #[arg(add = ArgValueCompleter::new(complete_target))]
    pub target: String,
}

#[instrument(name = "cmd.connect", skip_all)]
pub fn run(config: &Config, args: Args) -> Result<()> {
    let sessions = Sessions::gather(config)?;
    match sessions.named(&args.target) {
        Some(session) => Sessions::open(config, session),
        None => {
            let dir =
                Path::new(&args.target).resolve_dir().with_context(|| format!("No session named `{}`", args.target))?;
            Sessions::open(config, &sessions.for_dir(zoxide::listed_as(&dir).to_path_buf()))
        },
    }
}

/// [`complete_name`], then the directories `current` completes to.
fn complete_target(current: &OsStr) -> Vec<CompletionCandidate> {
    complete_name(current).into_iter().chain(PathCompleter::dir().complete(current)).collect()
}

/// The names of the sessions in the default config, Rex and zoxide that start with `current`,
/// each with its source.
pub(super) fn complete_name(current: &OsStr) -> Vec<CompletionCandidate> {
    let sessions = Config::load(&Config::default_path(), false).and_then(|config| Sessions::gather(&config));
    let names = sessions.as_ref().map_or(&[][..], Sessions::entries);
    named(names, &current.to_string_lossy()).collect()
}

fn named<'a>(sessions: &'a [Session], typed: &'a str) -> impl Iterator<Item = CompletionCandidate> + 'a {
    sessions
        .iter()
        .filter(move |session| session.name().starts_with(typed))
        .map(|session| CompletionCandidate::new(session.name()).help(Some(session.source().to_string().into())))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::{
        cli::NOTES,
        config::SessionConfig,
        rex::{self, Host, NewSession, NewWindow, RexSession, fake::FakeRex},
        zoxide::{self, fake::FakeZoxide},
    };

    fn connect(config_body: &str, target: &str) -> Result<()> {
        run(&Config::from_text(config_body).unwrap(), Args { target: target.into() })
    }

    #[test]
    fn connect_switches_to_a_running_session() {
        let rex = rex::set_client(FakeRex::running(&["base"]));

        connect(NOTES, "base").unwrap();

        assert_eq!(rex.selected().as_deref(), Some("base"));
        assert_eq!(rex.labels(), ["base"]);
    }

    #[test]
    fn connect_creates_a_configured_session_with_its_tabs_then_switches_to_it() {
        let rex = rex::set_client(FakeRex::running(&["base"]));

        connect(NOTES, "notes").unwrap();

        assert_eq!(rex.selected().as_deref(), Some("notes"));
        assert_eq!(
            rex.created("notes"),
            Some(NewSession {
                host: None,
                name: "notes".into(),
                path: "/notes".into(),
                command: Some("nvim".into()),
                windows: vec![NewWindow {
                    label: "git".into(),
                    path: "/notes".into(),
                    command: Some("lazygit".into()),
                }],
            })
        );
    }

    #[rstest]
    #[case::a_session_with_a_directory("notes", &["/notes", "/other"])]
    #[case::a_running_session_without_one("base", &["/other"])]
    fn connect_ranks_the_sessions_directory_first_in_zoxide(#[case] target: &str, #[case] ranked: &[&str]) {
        rex::set_client(FakeRex::running(&["base"]));
        let zoxide = zoxide::set_client(FakeZoxide::ranking(&[Path::new("/other")]));

        connect(NOTES, target).unwrap();

        assert_eq!(zoxide.ranked_dirs(), ranked.iter().map(Path::new).collect::<Vec<_>>());
    }

    #[rstest]
    #[case::a_repository_subdirectory("repo/src", "repo")]
    #[case::outside_any_repository("plain", "plain")]
    fn connect_to_a_directory_opens_its_repository_root(#[case] target: &str, #[case] opened: &str) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("repo/.git")).unwrap();
        std::fs::create_dir_all(root.join("repo/src")).unwrap();
        std::fs::create_dir_all(root.join("plain")).unwrap();
        let rex = rex::set_client(FakeRex::default());

        connect("", root.join(target).to_str().unwrap()).unwrap();

        let selected = rex.selected().unwrap();
        assert_eq!(rex.created(&selected).unwrap().path, root.join(opened));
    }

    #[test]
    fn connect_to_a_directory_uses_the_wildcard_it_matches() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("work/api")).unwrap();
        let rex = rex::set_client(FakeRex::default());
        let config = format!("[[wildcard]]\npattern = \"{}/work/*\"\ncommand = \"make dev\"\n", root.display());

        connect(&config, root.join("work/api").to_str().unwrap()).unwrap();

        assert_eq!(rex.created("work/api").unwrap().command.as_deref(), Some("make dev"));
    }

    #[test]
    fn a_refused_switch_reports_why_after_creating_the_session() {
        let rex = rex::set_client(FakeRex::default().failing("client.perform"));

        let error = connect(NOTES, "notes").unwrap_err();

        assert_eq!(format!("{error:#}"), "Failed to switch session: rex client.perform: remote control is off");
        assert_eq!(rex.labels(), ["notes"]);
    }

    const ON_BOX: &str = "[[session]]\nname = \"api\"\nhost = \"box\"\npath = \"~/api\"\ncommand = \"nvim {path} \
                          {name}\"\nwindows = [\"git\"]\n\n[windows.git]\ncommand = \"lazygit\"\npath = \"~\"\n";

    #[test]
    fn connect_creates_a_host_session_on_its_host_with_its_paths_as_written() {
        let rex = rex::set_client(FakeRex::default());
        let zoxide = zoxide::set_client(FakeZoxide::default());

        connect(ON_BOX, "api@box").unwrap();

        assert_eq!(rex.selected().as_deref(), Some("api@box"));
        assert_eq!(
            rex.created("api"),
            Some(NewSession {
                host: Some(Host::new("box")),
                name: "api".into(),
                path: "~/api".into(),
                command: Some("nvim ~/api api".into()),
                windows: vec![NewWindow { label: "git".into(), path: "~".into(), command: Some("lazygit".into()) }],
            })
        );
        assert!(zoxide.ranked_dirs().is_empty(), "a host's directory is not a zoxide visit");
    }

    #[test]
    fn connect_switches_to_a_host_session_left_out_of_the_listing_instead_of_creating_another() {
        let rex = rex::set_client(FakeRex::default().on_host("box", &["api"]).unlisting("box"));

        connect(ON_BOX, "api@box").unwrap();

        assert_eq!(rex.selected().as_deref(), Some("api@box"));
        assert_eq!(rex.labels(), ["api@box"]);
    }

    #[test]
    fn connect_to_a_host_that_cannot_be_reached_fails_without_creating() {
        let rex = rex::set_client(FakeRex::default().failing("target.resolve"));

        let error = connect(ON_BOX, "api@box").unwrap_err();

        assert_eq!(format!("{error:#}"), "rex target.resolve: remote control is off");
        assert!(rex.labels().is_empty());
    }

    #[test]
    fn connect_switches_to_the_session_on_the_named_host() {
        let rex = rex::set_client(FakeRex::running(&["api"]).on_host("box", &["api"]));

        connect(NOTES, "api@box").unwrap();

        assert_eq!(rex.selected().as_deref(), Some("api@box"));
        assert_eq!(rex.labels(), ["api", "api@box"]);
    }

    #[test]
    fn session_names_complete_with_their_source() {
        let config = Config {
            sessions: vec![SessionConfig { name: "notes".into(), path: "/notes".into(), ..SessionConfig::default() }],
            ..Config::default()
        };
        let sessions =
            Sessions::merge(&config, vec![RexSession::new("s1", "base")], None, vec!["/bar".into(), "/nope".into()]);

        let named: Vec<_> = named(sessions.entries(), "b")
            .map(|c| (c.get_value().to_string_lossy().into_owned(), c.get_help().map(ToString::to_string)))
            .collect();

        assert_eq!(named, [("base".into(), Some("rex".into())), ("bar".into(), Some("zoxide".into()))]);
    }
}
