use crate::interactive_browser::{
    browser_detail_info_lines as build_info_lines, browser_review_empty_line,
    browser_review_info_lines,
};
use crate::tui_shell;
use crate::tui_shell::pane_block;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::Color;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

use super::super::datasource_browse_state::{BrowserState, PaneFocus};
use super::super::datasource_browse_support::{detail_lines, review_lines, DatasourceBrowseItem};
use super::render_summary::blank_dash;

pub(super) fn detail_title(state: &BrowserState) -> String {
    if let Some(pending_delete) = state.pending_delete.as_ref() {
        format!("Delete {} ({})", pending_delete.name, pending_delete.uid)
    } else {
        "Detail".to_string()
    }
}

pub(super) fn detail_text(state: &BrowserState) -> String {
    if let Some(pending_delete) = state.pending_delete.as_ref() {
        return [
            format!("Delete datasource {}", blank_dash(&pending_delete.name)),
            format!("UID: {}", blank_dash(&pending_delete.uid)),
            format!("ID: {}", pending_delete.id),
            String::new(),
            "Confirm: y".to_string(),
            "Cancel: n/Esc/q".to_string(),
        ]
        .join("\n");
    }
    state
        .selected_item()
        .map(|item| {
            if item.is_org_row() {
                return [
                    format!("Org: {}", blank_dash(&item.org)),
                    format!("Org ID: {}", blank_dash(&item.org_id)),
                    format!("Datasources: {}", item.datasource_count),
                    String::new(),
                    "Org rows are scope headers for all-org browsing.".to_string(),
                    "Select a datasource row to edit or delete.".to_string(),
                ]
                .join("\n");
            }
            let mut lines = vec![
                format!("Name: {}", blank_dash(&item.name)),
                format!("Type: {}", blank_dash(&item.datasource_type)),
                format!("UID: {}", blank_dash(&item.uid)),
                format!(
                    "Org: {} ({})",
                    blank_dash(&item.org),
                    blank_dash(&item.org_id)
                ),
                String::new(),
            ];
            lines.extend(detail_lines(item));
            lines.join("\n")
        })
        .unwrap_or_else(|| "No datasource selected.".to_string())
}

pub(super) fn render_detail_panel(
    frame: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    state: &mut BrowserState,
) {
    let Some(item) = state.selected_item() else {
        let empty = Paragraph::new("No datasource selected.")
            .block(Block::default().borders(Borders::ALL).title("Detail"));
        frame.render_widget(empty, area);
        return;
    };

    let review = datasource_review_panel_lines(item);
    let review_height = review.len().clamp(1, 3) as u16 + 2;
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(review_height)])
        .split(area);

    render_focusable_lines(
        frame,
        sections[0],
        build_info_lines(&detail_lines(item)),
        "Facts",
        Color::LightCyan,
        Color::Rgb(16, 20, 27),
        (state.focus == PaneFocus::Facts).then_some(state.detail_scroll),
    );

    render_focusable_lines(
        frame,
        sections[1],
        review,
        "Review",
        Color::Yellow,
        Color::Rgb(28, 24, 16),
        (state.focus == PaneFocus::Review).then_some(state.detail_scroll),
    );
    state.page =
        tui_shell::PageStep::bordered(sections[usize::from(state.focus == PaneFocus::Review)]);
}

pub(super) fn datasource_review_panel_lines(item: &DatasourceBrowseItem) -> Vec<Line<'static>> {
    if item.is_org_row() {
        return vec![browser_review_empty_line(
            "Select a datasource row to inspect review evidence.",
        )];
    }
    let lines = review_lines(item);
    if lines.is_empty() {
        return vec![browser_review_empty_line(
            "No flagged settings or secret placeholders.",
        )];
    }
    browser_review_info_lines(&lines)
}

fn render_focusable_lines(
    frame: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    lines: Vec<Line<'static>>,
    title: &str,
    accent: Color,
    background: Color,
    scroll: Option<u16>,
) {
    let lines = if lines.is_empty() {
        vec![Line::from("-")]
    } else {
        lines
    };
    let focused = scroll.is_some();
    let selected = usize::from(scroll.unwrap_or_default()).min(lines.len() - 1);
    let block = if focused {
        pane_block(
            &format!("{title} {}/{}", selected + 1, lines.len()),
            true,
            accent,
            background,
        )
    } else {
        pane_block(title, false, accent, background)
    };
    let items = lines
        .into_iter()
        .map(|line| {
            ListItem::new(tui_shell::fit_line(
                line,
                area.width
                    .saturating_sub(if focused { 4 } else { 2 })
                    .into(),
            ))
        })
        .collect::<Vec<_>>();
    if focused {
        let mut state = ratatui::widgets::ListState::default();
        state.select(Some(selected));
        let list = List::new(items)
            .block(block)
            .highlight_symbol("▌ ")
            .repeat_highlight_symbol(true)
            .highlight_style(tui_shell::selection_style(true));
        frame.render_stateful_widget(list, area, &mut state);
    } else {
        let list = List::new(items).block(block);
        frame.render_widget(list, area);
    }
}
