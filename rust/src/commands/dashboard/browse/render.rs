#![cfg(feature = "tui")]
use crate::tui_shell;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState};

use super::browse_state::{BrowserState, PaneFocus, SearchDirection};

#[path = "render_detail.rs"]
mod browse_render_detail;
#[path = "render_footer.rs"]
mod browse_render_footer;
#[path = "render_rows.rs"]
mod browse_render_rows;

#[cfg(test)]
#[path = "render_rust_tests.rs"]
mod browse_render_rust_tests;

use self::browse_render_detail::render_detail_panel;
use self::browse_render_footer::controls;
use self::browse_render_rows::tree_items;

pub(crate) fn render_dashboard_browser_frame(frame: &mut ratatui::Frame, state: &mut BrowserState) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .split(frame.area());
    let tree_focused = state.focus == PaneFocus::Tree;
    let panes = tui_shell::browser_panes(outer[1], tree_focused, 52);
    let selected = state.selected_targets();
    let header = tui_shell::browser_header(
        outer[0].width,
        "Dashboard Browser",
        state.local_mode,
        summary(state, selected.len()),
    );
    frame.render_widget(header, outer[0]);

    let footer = tui_shell::browser_footer(outer[2].width, controls(state), &state.status);
    frame.render_widget(footer, outer[2]);
    if let Some(review) = &state.pending_delete {
        let plan = &review.plan;
        let title = format!(
            "{} · {} dashboards · {} folders",
            if review.is_batch() {
                "Selected"
            } else {
                "Delete"
            },
            plan.dashboards.len(),
            plan.folders.len()
        );
        let width = usize::from(outer[1].width.saturating_sub(4));
        let target = |kind: &str, uid: &str, name: &str, path: &str| {
            let text = format!("{kind}  {uid}  {name}  {path}");
            ListItem::new(tui_shell::wrap_value(Line::default(), &text, width))
        };
        let dashboards = plan
            .dashboards
            .iter()
            .map(|d| target("Dashboard", &d.uid, &d.title, &d.folder_path));
        let folders = plan
            .folders
            .iter()
            .map(|f| target("Folder", &f.uid, &f.title, &f.path));
        let list = List::new(dashboards.chain(folders))
            .block(tui_shell::pane_block(
                &title,
                true,
                Color::Red,
                Color::Reset,
            ))
            .highlight_symbol("▌ ")
            .highlight_style(tui_shell::selection_style(true));
        let mut cursor = ListState::default().with_selected(Some(review.cursor));
        frame.render_stateful_widget(list, outer[1], &mut cursor);
        return;
    }

    if !panes[0].is_empty() {
        let list = List::new(tree_items(
            &state.document.nodes,
            &selected,
            state.local_mode,
            panes[0].width.saturating_sub(4) as usize,
        ))
        .block(tui_shell::pane_block(
            "Tree",
            tree_focused,
            Color::LightBlue,
            Color::Rgb(16, 22, 30),
        ))
        .highlight_symbol(if tree_focused { "▌ " } else { "  " })
        .highlight_style(tui_shell::selection_style(tree_focused));
        frame.render_stateful_widget(list, panes[0], &mut state.list_state);
    }
    if !panes[1].is_empty() {
        render_detail_panel(frame, panes[1], state);
    }

    if let Some(edit_state) = state.pending_edit.as_ref() {
        edit_state.render(frame);
    }
    if let Some(external_edit_state) = state.pending_external_edit.as_ref() {
        external_edit_state.render(frame);
    }
    if let Some(external_edit_error_state) = state.pending_external_edit_error.as_ref() {
        external_edit_error_state.render(frame);
    }
    if let Some(history_state) = state.pending_history.as_ref() {
        history_state.render(frame);
    }
    if let Some(search_state) = state.pending_search.as_ref() {
        tui_shell::render_search(
            frame,
            matches!(search_state.direction, SearchDirection::Forward),
            &search_state.query,
        );
    }
    if let Some(notice) = state.completion_notice.as_ref() {
        tui_shell::render_overlay(
            frame,
            &notice.title,
            vec![
                Line::from(notice.body.clone()),
                Line::from(""),
                Line::from("Press any key to continue."),
            ],
            Color::Green,
        );
    }
}

fn summary(state: &BrowserState, selected: usize) -> Line<'static> {
    if state.pending_delete.is_some() {
        return Line::from(tui_shell::accent("Confirm delete", Color::LightRed));
    }
    let scope = &state.document.summary;
    let mut spans = vec![tui_shell::plain(state.selected_position_summary())];
    if selected > 0 {
        spans.push(tui_shell::accent(
            format!("  Selected {selected}"),
            Color::Yellow,
        ));
    }
    if !matches!(state.mode_summary(), "browse" | "local-browse" | "search") {
        spans.push(tui_shell::plain(format!("  {}", state.mode_summary())));
    } else if state.pending_search.is_none() && state.last_search.is_some() {
        spans.push(tui_shell::plain(format!("  {}", state.search_summary())));
    }
    if scope.org_count > 1 {
        spans.push(tui_shell::plain(format!("  {} orgs", scope.org_count)));
    }
    spans.push(Span::raw(format!(
        "  Folders {}  Dashboards {}",
        scope.folder_count, scope.dashboard_count
    )));
    if let Some(root) = &scope.root_path {
        spans.push(tui_shell::muted(format!("  Root {root}")));
    }
    Line::from(spans)
}
