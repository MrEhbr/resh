use std::{fmt, iter, time::Duration};

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};

use crate::{
    ext::StrExt,
    preview::{Head, MONTH, Repo},
    tui::theme,
};

/// Width of the labels before the values.
const LABEL_WIDTH: usize = 10;

/// Sparkline levels, lowest first.
const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// A repository above a folder's entries, a dimmed label per row: its branch, `HEAD` and its age,
/// its uncommitted files with their added and removed lines, and its commit count with commits per
/// month over the last year; then a blank row.
#[derive(Debug)]
pub(super) struct RepoSummary<'a> {
    repo: &'a Repo,
}

impl<'a> RepoSummary<'a> {
    pub(super) fn new(repo: &'a Repo) -> Self {
        Self { repo }
    }

    /// Its rows, the blank one included.
    pub(super) fn height(&self) -> u16 {
        4 + u16::from(self.repo.history.commits > 0)
    }
}

impl Widget for RepoSummary<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let Repo { branch, head, changed_files, line_changes, history } = self.repo;
        let row = |label: &str, value: Vec<Span<'static>>| {
            iter::once(Span::styled(format!("{label:<LABEL_WIDTH$}"), theme::MUTED)).chain(value).collect::<Line>()
        };
        let dot = || Span::styled(" · ", theme::MUTED);
        let branch = match branch {
            Some(branch) => Span::styled(branch.without_controls(), theme::BRANCH),
            None => Span::styled("detached", theme::MUTED),
        };
        let commit = match head {
            Some(Head { id, age }) => {
                vec![Span::raw(id.clone()), dot(), Span::styled(Ago(*age).to_string(), theme::MUTED)]
            },
            None => vec![Span::styled("none yet", theme::MUTED)],
        };
        let mut changes = vec![match changed_files {
            0 => Span::styled("clean", theme::SUCCESS),
            n => Span::styled(format!("{n} uncommitted"), theme::WARNING),
        }];
        let counts = [(line_changes.added, "+", theme::SUCCESS), (line_changes.removed, "−", theme::ERROR)];
        for (i, (n, sign, style)) in counts.into_iter().filter(|(n, ..)| *n > 0).enumerate() {
            changes.extend([if i == 0 { dot() } else { " ".into() }, Span::styled(format!("{sign}{n}"), style)]);
        }
        let mut rows = vec![row("Branch", vec![branch]), row("Commit", commit), row("Changes", changes)];
        if history.commits > 0 {
            let max = history.activity.iter().copied().max().unwrap_or(0).max(1);
            let bars: String = history.activity.iter().map(|&n| BARS[(n * (BARS.len() - 1)).div_ceil(max)]).collect();
            let commits = if history.complete {
                counted(history.commits, "commit")
            } else {
                format!("{}+ commits", history.commits)
            };
            rows.push(row(
                "History",
                vec![
                    Span::raw(commits),
                    dot(),
                    Span::styled(bars, theme::SUCCESS),
                    Span::styled(" past year", theme::MUTED),
                ],
            ));
        }
        Paragraph::new(rows).render(area, buf);
    }
}

/// A time span in its largest whole unit, like `3 days ago`.
#[derive(Debug)]
struct Ago(Duration);

impl fmt::Display for Ago {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let month = MONTH.as_secs();
        let units = [(12 * month, "year"), (month, "month"), (86_400, "day"), (3_600, "hour"), (60, "minute")];
        let seconds = self.0.as_secs();
        match units.iter().find(|(unit, _)| seconds >= *unit) {
            Some((unit, name)) => {
                write!(f, "{} ago", counted(usize::try_from(seconds / unit).unwrap_or(usize::MAX), name))
            },
            None => f.write_str("just now"),
        }
    }
}

fn counted(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::{
        preview::{History, LineChanges},
        tui::fixtures::text,
    };

    fn repo(head: Option<(&str, u64)>, changed_files: usize, lines: (usize, usize), history: History) -> Repo {
        Repo {
            branch: Some("main".into()),
            head: head.map(|(id, seconds)| Head { id: id.into(), age: Duration::from_secs(seconds) }),
            changed_files,
            line_changes: LineChanges { added: lines.0, removed: lines.1 },
            history,
        }
    }

    fn history(commits: usize, complete: bool, activity: [usize; 12]) -> History {
        History { commits, complete, activity }
    }

    #[rstest]
    #[case::with_history(
        repo(Some(("f0eedbb", 1_200)), 3, (120, 14), history(33, true, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 26])),
        &[
            "Branch    main",
            "Commit    f0eedbb · 20 minutes ago",
            "Changes   3 uncommitted · +120 −14",
            "History   33 commits · ▁▁▁▁▁▁▁▁▁▁▃█ past year",
            "",
        ],
    )]
    #[case::clean_with_one_commit(
        repo(Some(("abc1234", 2 * 86_400)), 0, (0, 0), history(1, true, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])),
        &["Branch    main", "Commit    abc1234 · 2 days ago", "Changes   clean", "History   1 commit · ▁▁▁▁▁▁▁▁▁▁▁█ past year", ""],
    )]
    #[case::only_removals(
        repo(Some(("abc1234", 0)), 1, (0, 5), history(1, true, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])),
        &["Branch    main", "Commit    abc1234 · just now", "Changes   1 uncommitted · −5", "History   1 commit · ▁▁▁▁▁▁▁▁▁▁▁█ past year", ""],
    )]
    #[case::cut_history_and_a_quiet_month(
        repo(Some(("abc1234", 0)), 0, (0, 0), history(5_000, false, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 26])),
        &["Branch    main", "Commit    abc1234 · just now", "Changes   clean", "History   5000+ commits · ▂▁▁▁▁▁▁▁▁▁▁█ past year", ""],
    )]
    #[case::no_commits_yet(
        repo(None, 1, (2, 0), history(0, true, [0; 12])),
        &["Branch    main", "Commit    none yet", "Changes   1 uncommitted · +2", ""],
    )]
    fn each_fact_gets_a_labeled_row_then_a_blank_one(#[case] repo: Repo, #[case] expected: &[&str]) {
        let summary = RepoSummary::new(&repo);
        let mut buf = Buffer::empty(Rect::new(0, 0, 60, summary.height()));

        summary.render(buf.area, &mut buf);

        assert_eq!(text(&buf), expected);
    }

    #[test]
    fn a_detached_head_is_named_so() {
        let repo = Repo { branch: None, ..repo(None, 0, (0, 0), history(0, true, [0; 12])) };
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 1));

        RepoSummary::new(&repo).render(buf.area, &mut buf);

        assert_eq!(text(&buf), ["Branch    detached"]);
    }

    #[rstest]
    #[case::under_a_minute(59, "just now")]
    #[case::one_minute(60, "1 minute ago")]
    #[case::hours(7_200, "2 hours ago")]
    #[case::days(3 * 86_400, "3 days ago")]
    #[case::months(40 * 86_400, "1 month ago")]
    #[case::years(800 * 86_400, "2 years ago")]
    fn age_is_told_in_its_largest_whole_unit(#[case] seconds: u64, #[case] expected: &str) {
        assert_eq!(Ago(Duration::from_secs(seconds)).to_string(), expected);
    }
}
