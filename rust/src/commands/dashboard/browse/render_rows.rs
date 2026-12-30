#![cfg(feature = "tui")]
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;

use super::super::browse_state::BrowseSelectionTarget;
use super::super::browse_support::{DashboardBrowseNode, DashboardBrowseNodeKind};

pub(super) fn tree_items(
    nodes: &[DashboardBrowseNode],
    selected_targets: &[BrowseSelectionTarget],
    local_mode: bool,
    width: usize,
) -> Vec<ListItem<'static>> {
    nodes
        .iter()
        .map(|node| {
            let prefix = match node.kind {
                DashboardBrowseNodeKind::Org => format!("ORG {}  ", node.org_id),
                ref kind => {
                    let marker = if local_mode && selected_targets.is_empty() {
                        ""
                    } else if *kind == DashboardBrowseNodeKind::Folder {
                        "    "
                    } else if node_is_selected(node, selected_targets) {
                        "[x] "
                    } else {
                        "[ ] "
                    };
                    let symbol = if *kind == DashboardBrowseNodeKind::Folder {
                        "+"
                    } else {
                        "-"
                    };
                    format!(
                        "{marker}{}{symbol} ",
                        "  ".repeat(node.depth.min(width / 4))
                    )
                }
            };
            let style = match node.kind {
                DashboardBrowseNodeKind::Dashboard => Style::default().fg(Color::White),
                _ => Style::default()
                    .fg(Color::LightBlue)
                    .add_modifier(Modifier::BOLD),
            };
            let line = Line::from(vec![
                Span::styled(prefix, Style::default().fg(Color::Gray)),
                Span::styled(node.title.clone(), style),
            ]);
            ListItem::new(crate::tui_shell::fit_line(line, width))
        })
        .collect()
}

fn node_is_selected(
    node: &DashboardBrowseNode,
    selected_targets: &[BrowseSelectionTarget],
) -> bool {
    selected_targets.iter().any(|target| {
        target.kind == node.kind
            && target.org_id == node.org_id
            && target.uid == node.uid
            && target.path == node.path
    })
}
