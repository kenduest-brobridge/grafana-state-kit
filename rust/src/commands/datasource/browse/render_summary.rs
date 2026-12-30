use crate::tui_shell;
use ratatui::style::Color;
use ratatui::text::Line;

use super::super::datasource_browse_state::BrowserState;

pub(super) fn summary_line(state: &BrowserState, compact: bool) -> Line<'static> {
    let doc = &state.document;
    let scope = if doc.org_count > 1 {
        format!("{} · {} orgs", doc.scope_label, doc.org_count)
    } else {
        format!("{} ({})", blank_dash(&doc.org), blank_dash(&doc.org_id))
    };
    let mut spans = vec![];
    if state.pending_delete.is_some() {
        spans.push(tui_shell::accent("Confirm delete  ", Color::LightRed));
    } else if state.pending_edit.is_some() {
        spans.push(tui_shell::accent("Edit  ", Color::Yellow));
    }
    if compact && state.selected_item().is_some() {
        spans.push(tui_shell::plain(format!(
            "{}  {scope}",
            state.selected_position_summary()
        )));
    } else {
        spans.push(tui_shell::plain(format!(
            "{scope}  Sources {}",
            doc.datasource_count
        )));
    }
    if !compact && state.selected_item().is_some() {
        spans.push(tui_shell::muted(format!(
            "  {} {}",
            state.selected_kind_summary(),
            state.selected_position_summary()
        )));
    }
    if state.last_search.is_some() && state.pending_search.is_none() {
        spans.push(tui_shell::plain(format!("  {}", state.search_summary())));
    }
    Line::from(spans)
}

pub(super) fn blank_dash(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "-"
    } else {
        trimmed
    }
}
