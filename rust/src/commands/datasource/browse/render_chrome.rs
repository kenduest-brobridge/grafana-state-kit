#![cfg(feature = "tui")]

use super::datasource_browse_state::{BrowserState, PaneFocus, SearchDirection};
use crate::tui_shell;

pub(super) fn controls(state: &BrowserState) -> Vec<(&'static str, &'static str)> {
    if state.pending_delete.is_some() {
        vec![("Esc", "cancel"), ("y", "confirm delete"), ("n", "cancel")]
    } else if state.pending_edit.is_some() {
        vec![
            ("Esc", "cancel"),
            ("Ctrl+S", "save"),
            ("Tab", "next field"),
            ("Shift+Tab", "previous field"),
            ("Ctrl+X", "close"),
        ]
    } else if state.pending_search.is_some() {
        Vec::new()
    } else {
        let (target, movement) = match state.focus {
            PaneFocus::List => ("details", "move"),
            PaneFocus::Facts => ("review", "scroll"),
            PaneFocus::Review => ("list", "scroll"),
        };
        let mut keys = vec![
            ("Esc/q", "exit"),
            ("Tab", target),
            ("↑↓", movement),
            ("/?", "search"),
        ];
        if state.selected_item().is_some_and(|item| !item.is_org_row()) {
            keys.extend([("e", "edit"), ("d", "delete")]);
        }
        keys.extend([
            ("l", "refresh"),
            ("n", "repeat"),
            ("Shift+Tab", "previous pane"),
        ]);
        keys
    }
}

pub(super) fn render_search_prompt(
    frame: &mut ratatui::Frame,
    direction: SearchDirection,
    query: &str,
) {
    tui_shell::render_search(frame, direction == SearchDirection::Forward, query);
}
