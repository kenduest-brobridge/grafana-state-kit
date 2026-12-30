#![cfg(feature = "tui")]
#![cfg_attr(test, allow(dead_code))]

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

use crate::tui_shell;

use super::{OverviewPane, OverviewWorkbenchState, SearchDirection};

fn pane_list(title: &str, focused: bool, rows: Vec<ListItem<'static>>) -> List<'static> {
    List::new(rows)
        .block(tui_shell::pane_block(
            title,
            focused,
            Color::Cyan,
            Color::Black,
        ))
        .highlight_symbol(if focused { "▌ " } else { "  " })
        .highlight_style(tui_shell::selection_style(focused))
}

fn row(label: &str, metadata: String, width: u16) -> ListItem<'static> {
    let mut line = Line::from(label.to_string());
    let suffix = Span::styled(format!("  {metadata}"), Style::default().fg(Color::Gray));
    // Reserve the two borders and selection marker before adding optional detail.
    if line.width() + suffix.width() + 4 <= usize::from(width) {
        line.push_span(suffix);
    }
    ListItem::new(tui_shell::fit_line(line, width.saturating_sub(4).into()))
}

fn position(state: &ListState) -> usize {
    state.selected().map_or(0, |index| index + 1)
}

fn render_pane(
    frame: &mut ratatui::Frame,
    area: Rect,
    state: &mut OverviewWorkbenchState,
    pane: OverviewPane,
    views_hidden: bool,
) {
    let focused = state.focus == pane;
    let context = state
        .current_section()
        .filter(|section| views_hidden && focused && !section.views.is_empty())
        .map(|section| {
            format!(
                "  View {}/{}",
                position(&state.view_state),
                section.views.len()
            )
        })
        .unwrap_or_default();
    match pane {
        OverviewPane::ProjectHome => {
            frame.render_widget(
                Paragraph::new(state.project_home_lines().join("\n\n"))
                    .wrap(Wrap { trim: true })
                    .block(tui_shell::pane_block(
                        "Project Home",
                        true,
                        Color::Cyan,
                        Color::Black,
                    )),
                area,
            );
        }
        OverviewPane::Sections => {
            let sections = &state.document.sections;
            let title = format!(
                "Sections {}/{}{context}",
                position(&state.section_state),
                sections.len()
            );
            let rows = sections
                .iter()
                .map(|section| row(&section.label, section.subtitle.clone(), area.width))
                .collect();
            frame.render_stateful_widget(
                pane_list(&title, focused, rows),
                area,
                &mut state.section_state,
            );
        }
        OverviewPane::Views => {
            let views = state
                .current_section()
                .map(|section| section.views.as_slice())
                .unwrap_or_default();
            let title = format!("Views {}/{}", position(&state.view_state), views.len());
            let rows = views
                .iter()
                .map(|view| row(&view.label, format!("({})", view.items.len()), area.width))
                .collect();
            frame.render_stateful_widget(
                pane_list(&title, focused, rows),
                area,
                &mut state.view_state,
            );
        }
        OverviewPane::Items => {
            let items = state.current_items();
            let title = format!(
                "Items {}/{}{context}",
                position(&state.item_state),
                items.len()
            );
            let rows = items
                .iter()
                .map(|item| {
                    row(
                        &item.title,
                        format!("[{}] {}", item.kind, item.meta),
                        area.width,
                    )
                })
                .collect();
            frame.render_stateful_widget(
                pane_list(&title, focused, rows),
                area,
                &mut state.item_state,
            );
        }
        OverviewPane::Details => {
            let lines = state.current_detail_lines();
            let index = usize::from(state.detail_scroll).min(lines.len().saturating_sub(1));
            let title = format!("Details  line {}/{}{context}", index + 1, lines.len());
            let width = usize::from(area.width.saturating_sub(4));
            let rows: Vec<_> = lines
                .into_iter()
                .map(|(label, value)| {
                    let prefix = if label.is_empty() {
                        Line::default()
                    } else {
                        tui_shell::detail_line(label, "")
                    };
                    ListItem::new(tui_shell::wrap_value(prefix, value, width))
                })
                .collect();
            state.page = tui_shell::PageStep::items(area.height.saturating_sub(2), index, &rows);
            let mut selection = ListState::default().with_selected(Some(index));
            frame.render_stateful_widget(pane_list(&title, focused, rows), area, &mut selection);
        }
    }
}

fn render_body(frame: &mut ratatui::Frame, area: Rect, state: &mut OverviewWorkbenchState) {
    use OverviewPane::{Details, Items, ProjectHome, Sections, Views};

    if state.focus == ProjectHome {
        render_pane(frame, area, state, ProjectHome, false);
    } else if area.width < 140 {
        let panes = match state.focus {
            Sections | Views => [Sections, Views],
            _ => [Items, Details],
        };
        let areas = tui_shell::browser_panes(area, panes[0] == state.focus, 45);
        let views_hidden = panes[1] != Views || areas[1].is_empty();
        for (pane, rect) in panes.into_iter().zip(areas) {
            if !rect.is_empty() {
                render_pane(frame, rect, state, pane, views_hidden);
            }
        }
    } else {
        let areas = Layout::horizontal([21, 19, 26, 34].map(Constraint::Percentage)).split(area);
        for (pane, rect) in [Sections, Views, Items, Details]
            .into_iter()
            .zip(areas.iter())
        {
            render_pane(frame, *rect, state, pane, false);
        }
    }
}

pub(super) fn render_overview_frame(
    frame: &mut ratatui::Frame,
    state: &mut OverviewWorkbenchState,
) {
    let area = frame.area();
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .areas(area);
    let overall = &state.document.project_status.overall;
    let summary = Line::from(vec![
        tui_shell::accent(
            state.overall_label().to_string(),
            if overall.blocker_count > 0 || overall.status == "blocked" {
                Color::LightRed
            } else if overall.warning_count > 0 || overall.status == "partial" {
                Color::Yellow
            } else {
                Color::White
            },
        ),
        tui_shell::plain(format!(
            "  {} blocker{}  {} warning{}",
            overall.blocker_count,
            if overall.blocker_count == 1 { "" } else { "s" },
            overall.warning_count,
            if overall.warning_count == 1 { "" } else { "s" }
        )),
    ]);
    frame.render_widget(
        tui_shell::browser_header(area.width, "Overview", true, summary),
        header,
    );

    let mut controls = vec![("Esc/q", "exit"), ("Tab", "next")];
    if state.focus == OverviewPane::ProjectHome {
        if state.project_home_target_section_index().is_some() {
            controls.push(("Enter", "open handoff"));
        }
    } else {
        controls.push(("h", "home"));
    }
    controls.push(("/?", "search"));
    if state.focus != OverviewPane::ProjectHome {
        controls.push(("↑↓", "move"));
    }
    controls.push(("n", "repeat"));
    if area.width >= 100 {
        controls.insert(2, ("Shift+Tab", "previous"));
    } else {
        controls.push(("Shift+Tab", "previous"));
    }
    if state.focus == OverviewPane::Details {
        controls.push(("PgUp/PgDn", "scroll"));
    }
    if state.focus != OverviewPane::ProjectHome {
        controls.push(("Home/End", "jump"));
    }
    let mut status = if !state.search_status.is_empty() {
        state.search_status.clone()
    } else if state.focus == OverviewPane::ProjectHome {
        format!(
            "{} artifacts  {} sections",
            state.document.summary.artifact_count,
            state.document.sections.len()
        )
    } else {
        state
            .current_section()
            .map(|section| format!("{} / {}", section.label, state.current_view_label()))
            .unwrap_or_else(|| "No sections available.".to_string())
    };
    if overall.status == "partial"
        && overall.present_count < overall.domain_count
        && state.search_status.is_empty()
        && state.focus != OverviewPane::ProjectHome
    {
        status.push_str(&format!(
            "  Domains {}/{}",
            overall.present_count, overall.domain_count
        ));
    }
    render_body(frame, body, state);
    if let Some(search) = &state.pending_search {
        frame.render_widget(Paragraph::new(status), footer);
        tui_shell::render_search(
            frame,
            search.direction == SearchDirection::Forward,
            &search.query,
        );
    } else {
        frame.render_widget(
            tui_shell::browser_footer(area.width, &controls, &status),
            footer,
        );
    }
}
