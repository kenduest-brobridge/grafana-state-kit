#![cfg(feature = "tui")]
use super::super::browse_state::{BrowserState, PaneFocus};
use super::super::browse_support::DashboardBrowseNodeKind;

pub(super) fn controls(state: &BrowserState) -> &'static [(&'static str, &'static str)] {
    if state.completion_notice.is_some() {
        return &[("Any key", "continue")];
    }
    if state.pending_external_edit_error.is_some() {
        return &[("Esc/q", "close"), ("r/Enter", "retry")];
    }
    if state.pending_history.is_some() {
        // The history dialog owns its restore and message editing prompts.
        return &[];
    }
    if state.pending_search.is_some() {
        return &[];
    }
    if let Some(edit) = &state.pending_external_edit {
        if edit.editing_save_path {
            return &[("Esc", "cancel"), ("Enter", "save draft")];
        }
        return &[
            ("Esc/q", "discard"),
            ("a/Enter", "apply live"),
            ("w", "draft filename"),
            ("p", "refresh preview"),
        ];
    }
    if state.pending_edit.is_some() {
        return &[
            ("Esc", "cancel"),
            ("Ctrl+S", "save"),
            ("Ctrl+X", "close"),
            ("Tab", "next field"),
            ("Shift+Tab", "previous field"),
        ];
    }
    if state.pending_delete.is_some() {
        return &[
            ("n/Esc", "cancel"),
            ("y", "confirm delete"),
            ("q", "exit"),
            ("↑↓", "scroll"),
        ];
    }
    if state.focus == PaneFocus::Facts {
        return &[
            ("Esc/q", "exit"),
            ("Tab", "tree"),
            ("↑↓", "scroll"),
            ("/?", "search"),
            ("PgUp/PgDn", "page"),
            ("Home/End", "jump"),
            ("n", "repeat"),
            ("l", "refresh"),
        ];
    }
    if !state.local_mode
        && state
            .selected_node()
            .is_some_and(|node| node.kind == DashboardBrowseNodeKind::Dashboard)
    {
        return &[
            ("Esc/q", "exit"),
            ("Tab", "details"),
            ("↑↓", "move"),
            ("/?", "search"),
            ("Space", "select"),
            ("e", "edit"),
            ("h", "history"),
            ("d", "delete"),
            ("l", "refresh"),
        ];
    }
    &[
        ("Esc/q", "exit"),
        ("Tab", "details"),
        ("↑↓", "move"),
        ("/?", "search"),
        ("n", "repeat"),
        ("l", "refresh"),
        ("Home/End", "jump"),
    ]
}
