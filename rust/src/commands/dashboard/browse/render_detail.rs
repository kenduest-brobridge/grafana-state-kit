#![cfg(feature = "tui")]
use crate::tui_shell;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::Line;
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use super::super::browse_state::{BrowserState, PaneFocus};
use super::super::browse_support::DashboardBrowseNodeKind;

pub(crate) fn render_detail_panel(
    frame: &mut ratatui::Frame,
    area: Rect,
    state: &mut BrowserState,
) {
    let focused = state.focus == PaneFocus::Facts;
    let title = match state.selected_node() {
        Some(_) => format!("Facts · {}", state.selected_kind_summary()),
        None => "Facts".to_string(),
    };
    let block = tui_shell::pane_block(&title, focused, Color::LightCyan, Color::Rgb(16, 22, 30));
    let Some(node) = state.selected_node() else {
        frame.render_widget(Paragraph::new("No item selected.").block(block), area);
        return;
    };
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    if !state.local_mode && inner.height >= 5 {
        let hints: &[&str] = match node.kind {
            DashboardBrowseNodeKind::Dashboard if state.has_selected_targets() => &[
                "r rename   m move   h history   v refresh",
                "e edit   E raw JSON   d delete selected",
            ],
            DashboardBrowseNodeKind::Dashboard => &[
                "r rename   m move   h history   v refresh",
                "e edit   E raw JSON   d delete   Space select",
            ],
            _ if state.has_selected_targets() => &["d delete selected dashboards"],
            DashboardBrowseNodeKind::Folder => &[
                "d delete dashboards in subtree",
                "D delete subtree including folders",
            ],
            DashboardBrowseNodeKind::Org => &[],
        };
        inner.height -= hints.len() as u16;
        for (i, hint) in hints.iter().enumerate() {
            let row = Rect::new(inner.x, inner.bottom() + i as u16, inner.width, 1);
            frame.render_widget(Paragraph::new(tui_shell::muted(*hint)), row);
        }
    }
    let width = usize::from(inner.width.saturating_sub(if focused { 2 } else { 0 }));
    let items: Vec<_> = state
        .selected_details()
        .map(|line| fact_item(line, width))
        .collect();
    state.page = tui_shell::PageStep::items(inner.height, state.detail_scroll.into(), &items);
    let list = List::new(items);
    if focused {
        let mut cursor = ListState::default().with_selected(Some(state.detail_scroll.into()));
        frame.render_stateful_widget(
            list.highlight_symbol("▌ ")
                .highlight_style(tui_shell::selection_style(true)),
            inner,
            &mut cursor,
        );
    } else {
        frame.render_widget(list, inner);
    }
}

// Keep each fact a single selectable item even when its value spans several terminal rows.
fn fact_item(line: &str, width: usize) -> ListItem<'static> {
    if line == "Live details:" {
        return ListItem::new(Line::from(tui_shell::accent(
            "Live details",
            Color::LightCyan,
        )));
    }
    let (row, value) = if let Some((label, value)) = line.split_once(": ") {
        let prefix = tui_shell::detail_line(label, "");
        if prefix.width() < width {
            (prefix, value)
        } else {
            (Line::from(tui_shell::muted(format!("{label}  "))), value)
        }
    } else {
        (Line::default(), line)
    };
    ListItem::new(tui_shell::wrap_value(row, value, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_values_wrap_by_terminal_cells() {
        assert_eq!(fact_item("Title: 監控資料", 10).height(), 2);
        assert_eq!(fact_item("Title: CPU", 10).height(), 1);
    }

    #[test]
    fn dashboard_browse_render_detail_does_not_wrap_muted_shell_span() {
        let source = include_str!("render_detail.rs");
        let wrapper_signature = format!("{}{}(", "fn ", "muted");
        assert!(
            !source.contains(&wrapper_signature),
            "dashboard browse detail rendering should call tui_shell::muted directly instead of \
             carrying a local muted delegate wrapper"
        );
    }

    #[test]
    fn dashboard_browse_render_detail_does_not_wrap_boxed_shell_span() {
        let source = include_str!("render_detail.rs");
        let wrapper_signature = format!("{}{}(", "fn ", "plain_boxed");
        assert!(
            !source.contains(&wrapper_signature),
            "dashboard browse detail rendering should call tui_shell::boxed directly instead of \
             carrying a local plain_boxed delegate wrapper"
        );
    }

    #[test]
    fn dashboard_browse_detail_does_not_keep_generic_build_info_wrapper() {
        let source = include_str!("render_detail.rs");
        let wrapper_signature = format!("{}{}(", "fn ", "build_info_lines");
        assert!(
            !source.contains(&wrapper_signature),
            "dashboard browse detail rendering should use a domain-specific fact-line builder \
             name instead of carrying a generic build_info_lines helper-drift candidate"
        );
    }
}
