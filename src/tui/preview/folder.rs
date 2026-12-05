use std::str::FromStr;

use devicons::FileIcon;
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};

use super::repo_summary::RepoSummary;
use crate::{ext::StrExt, preview::Folder, tui::theme};

/// A folder: its repository's summary when it is in one, then its entries in order, each after its
/// file-type icon, directories bold and hidden entries dimmed; the last row counts the entries that
/// do not fit. Names are drawn without their control characters.
#[derive(Debug)]
pub(super) struct FolderView<'a> {
    folder: &'a Folder,
}

impl<'a> FolderView<'a> {
    pub(super) fn new(folder: &'a Folder) -> Self {
        Self { folder }
    }

    fn entry(&self, name: &str, dir: bool) -> Line<'static> {
        let (icon, icon_style, label, label_style) = if dir {
            let label = format!("{}/", name.without_controls());
            (FileIcon::from(format!("{name}/")).icon, theme::ACCENT, label, theme::ACCENT.bold())
        } else {
            let icon = FileIcon::from(self.folder.path.join(name));
            let color = Style::new().fg(Color::from_str(icon.color).unwrap_or_default());
            (icon.icon, color, name.without_controls(), Style::new())
        };
        let hidden = |style: Style| if name.starts_with('.') { style.dim() } else { style };
        Line::from(vec![Span::styled(format!("{icon} "), hidden(icon_style)), Span::styled(label, hidden(label_style))])
    }
}

impl Widget for FolderView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let summary = self.folder.repo.as_ref().map(RepoSummary::new);
        let [summary_area, entries_area] = Layout::vertical([
            Constraint::Length(summary.as_ref().map_or(0, RepoSummary::height)),
            Constraint::Fill(1),
        ])
        .areas(area);
        if let Some(summary) = summary {
            summary.render(summary_area, buf);
        }
        let entries = &self.folder.entries;
        let room = usize::from(entries_area.height);
        let shown = if entries.len() > room { room.saturating_sub(1) } else { entries.len() };
        let more =
            (shown < entries.len()).then(|| Line::styled(format!("… {} more", entries.len() - shown), theme::MUTED));
        let rows = entries[..shown].iter().map(|(name, dir)| self.entry(name, *dir)).chain(more);
        Paragraph::new(rows.collect::<Vec<_>>()).render(entries_area, buf);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Modifier;
    use rstest::rstest;

    use super::*;
    use crate::{
        preview::{History, LineChanges, Repo},
        tui::fixtures::text,
    };

    const PATH: &str = "/nonexistent";

    /// A repository on `main` with no commits and no changes.
    fn empty_repo() -> Repo {
        Repo {
            branch: Some("main".into()),
            head: None,
            changed_files: 0,
            line_changes: LineChanges::default(),
            history: History { commits: 0, complete: true, activity: [0; 12] },
        }
    }

    fn folder(entries: &[(&str, bool)], repo: Option<Repo>) -> Folder {
        Folder { path: PATH.into(), entries: entries.iter().map(|&(name, dir)| (name.to_owned(), dir)).collect(), repo }
    }

    fn draw(folder: &Folder, height: u16) -> Buffer {
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, height));
        FolderView::new(folder).render(buf.area, &mut buf);
        buf
    }

    fn icon(name: &str) -> char {
        FileIcon::from(format!("{PATH}/{name}")).icon
    }

    #[test]
    fn entries_are_drawn_in_order_each_after_its_icon() {
        let folder = folder(&[(".github", true), ("src", true), ("Cargo.toml", false)], None);

        let rows = text(&draw(&folder, 3));

        assert_eq!(
            rows,
            [
                format!("{} .github/", icon(".github/")),
                format!("{} src/", icon("src/")),
                format!("{} Cargo.toml", icon("Cargo.toml")),
            ]
        );
    }

    #[test]
    fn directories_are_bold_hidden_entries_dim_and_icons_in_their_color() {
        let folder = folder(&[(".github", true), ("Cargo.toml", false)], None);

        let buf = draw(&folder, 2);

        assert_eq!(buf[(2, 0)].fg, theme::ACCENT.fg.unwrap());
        assert!(buf[(2, 0)].modifier.contains(Modifier::BOLD | Modifier::DIM));
        assert_eq!(buf[(0, 1)].fg, Color::from_str(FileIcon::from("Cargo.toml").color).unwrap());
        assert!(!buf[(2, 1)].modifier.contains(Modifier::DIM));
    }

    #[rstest]
    #[case::fits_exactly(4, false, 4, &["f0", "f1", "f2", "f3"])]
    #[case::one_too_many(5, false, 4, &["f0", "f1", "f2", "… 2 more"])]
    #[case::below_a_summary(5, true, 6, &["f0", "… 4 more"])]
    fn entries_that_do_not_fit_are_counted(
        #[case] count: usize,
        #[case] in_repo: bool,
        #[case] height: u16,
        #[case] expected: &[&str],
    ) {
        let names: Vec<String> = (0..count).map(|n| format!("f{n}")).collect();
        let entries: Vec<_> = names.iter().map(|name| (name.as_str(), false)).collect();
        let repo = in_repo.then(empty_repo);

        let rows = text(&draw(&folder(&entries, repo), height));

        let file =
            |name: &str| if name.starts_with('…') { name.to_owned() } else { format!("{} {name}", icon(name)) };
        let summary_rows = if in_repo { 4 } else { 0 };
        assert_eq!(rows[summary_rows..], expected.iter().map(|name| file(name)).collect::<Vec<_>>());
    }

    #[test]
    fn a_repository_is_summed_up_above_the_entries() {
        let rows = text(&draw(&folder(&[("a.txt", false)], Some(empty_repo())), 5));

        assert_eq!(
            rows,
            [
                "Branch    main".to_owned(),
                "Commit    none yet".into(),
                "Changes   clean".into(),
                String::new(),
                format!("{} a.txt", icon("a.txt")),
            ]
        );
    }
}
