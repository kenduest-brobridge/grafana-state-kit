#![cfg(feature = "tui")]

use crate::tui_shell;
use crate::tui_shell::pane_block;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::Color;
use ratatui::text::Line;
use ratatui::widgets::List;

use super::datasource_browse_render_chrome::{controls, render_search_prompt};
use super::datasource_browse_state::{BrowserState, PaneFocus};

#[path = "render_detail.rs"]
mod render_detail;
#[path = "render_list.rs"]
mod render_list;
#[path = "render_summary.rs"]
mod render_summary;

#[cfg(test)]
use render_detail::datasource_review_panel_lines;
use render_detail::{detail_text, detail_title, render_detail_panel};
use render_list::build_list_items;
use render_summary::summary_line;

pub(crate) fn render_datasource_browser_frame(
    frame: &mut ratatui::Frame,
    state: &mut BrowserState,
) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .split(frame.area());
    let panes = tui_shell::browser_panes(outer[1], state.focus == PaneFocus::List, 44);
    let summary = summary_line(state, panes[0].is_empty() || panes[1].is_empty());
    let header = tui_shell::browser_header(outer[0].width, "Datasource Browser", false, summary);
    frame.render_widget(header, outer[0]);

    if !panes[0].is_empty() {
        let list = List::new(build_list_items(
            &state.document.items,
            panes[0].width.saturating_sub(4).into(),
        ))
        .block(pane_block(
            "List",
            state.focus == PaneFocus::List,
            Color::LightBlue,
            Color::Rgb(14, 20, 27),
        ))
        .highlight_symbol(if state.focus == PaneFocus::List {
            "▌ "
        } else {
            "  "
        })
        .repeat_highlight_symbol(true)
        .highlight_style(tui_shell::selection_style(state.focus == PaneFocus::List));
        frame.render_stateful_widget(list, panes[0], &mut state.list_state);
    }
    if !panes[1].is_empty() {
        render_detail_panel(frame, panes[1], state);
    }

    let footer = tui_shell::browser_footer(outer[2].width, &controls(state), &state.status);
    frame.render_widget(footer, outer[2]);

    if let Some(edit_state) = state.pending_edit.as_ref() {
        edit_state.render(frame);
    }
    if state.pending_delete.is_some() {
        tui_shell::render_overlay(
            frame,
            &detail_title(state),
            detail_text(state)
                .lines()
                .map(|line| Line::from(line.to_string()))
                .collect(),
            Color::Red,
        );
    }
    if let Some(search_state) = state.pending_search.as_ref() {
        render_search_prompt(frame, search_state.direction, &search_state.query);
    }
}

#[cfg(test)]
mod tests {
    use super::super::datasource_browse_support::{DatasourceBrowseDocument, DatasourceBrowseItem};
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn render_sources() -> String {
        [
            include_str!("render.rs"),
            include_str!("render_detail.rs"),
            include_str!("render_list.rs"),
            include_str!("render_summary.rs"),
        ]
        .join("\n")
    }

    #[test]
    fn datasource_browse_render_does_not_wrap_muted_shell_span() {
        let source = render_sources();
        let wrapper_signature = format!("{}{}(", "fn ", "muted");
        assert!(
            !source.contains(&wrapper_signature),
            "datasource browse rendering should call tui_shell::muted directly instead of \
             carrying a local muted delegate wrapper"
        );
    }

    #[test]
    fn datasource_browse_render_does_not_wrap_boxed_shell_span() {
        let source = render_sources();
        let wrapper_signature = format!("{}{}(", "fn ", "plain_boxed");
        assert!(
            !source.contains(&wrapper_signature),
            "datasource browse rendering should call tui_shell::boxed directly instead of \
             carrying a local plain_boxed delegate wrapper"
        );
    }

    #[test]
    fn datasource_browse_render_does_not_wrap_control_line_shell_rows() {
        let source = render_sources();
        let wrapper_signature = format!("{}{}(", "fn ", "control_line");
        assert!(
            !source.contains(&wrapper_signature),
            "datasource browse rendering should call shared tui_shell control-line helpers directly \
             instead of carrying a local control_line delegate wrapper"
        );
    }

    fn empty_document() -> DatasourceBrowseDocument {
        DatasourceBrowseDocument {
            org: "Main Org.".to_string(),
            org_id: "1".to_string(),
            org_count: 1,
            datasource_count: 0,
            scope_label: "current-org".to_string(),
            items: Vec::new(),
        }
    }

    #[test]
    fn empty_header_keeps_scope_without_idle_status() {
        let line = summary_line(&BrowserState::new(empty_document()), true).to_string();
        assert!(line.contains("Main Org.") && line.contains("Sources 0"));
        assert!(!line.contains("Search"));
    }

    #[test]
    fn summary_lines_surface_pending_delete_mode() {
        let mut state = BrowserState::new(empty_document());
        state.pending_delete = Some(super::super::datasource_browse_state::PendingDelete {
            uid: "uid-1".to_string(),
            name: "Prom".to_string(),
            id: 7,
        });
        assert!(summary_line(&state, true)
            .to_string()
            .contains("Confirm delete"));
    }

    #[test]
    fn pending_delete_detail_uses_compact_confirmation_controls() {
        let mut state = BrowserState::new(empty_document());
        state.pending_delete = Some(super::super::datasource_browse_state::PendingDelete {
            uid: "uid-1".to_string(),
            name: "Prom".to_string(),
            id: 7,
        });

        let rendered = detail_text(&state);

        assert!(rendered.contains("Confirm: y"));
        assert!(rendered.contains("Cancel: n/Esc/q"));
        assert!(!rendered.contains("Press n, Esc, or q"));
    }

    #[test]
    fn search_prompt_uses_compact_apply_cancel_repeat_hint() {
        let mut terminal = Terminal::new(TestBackend::new(90, 16)).unwrap();

        terminal
            .draw(|frame| {
                render_search_prompt(
                    frame,
                    super::super::datasource_browse_state::SearchDirection::Backward,
                    "prom",
                )
            })
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Enter search"));
        assert!(screen.contains("Esc cancel"));
        assert!(screen.contains("n repeat"));
        assert!(!screen.contains("repeat last search"));
    }

    #[test]
    fn summary_lines_surface_selection_and_search_context() {
        let mut state = BrowserState::new(DatasourceBrowseDocument {
            org: "All visible orgs".to_string(),
            org_id: "-".to_string(),
            org_count: 2,
            datasource_count: 1,
            scope_label: "all-orgs".to_string(),
            items: vec![
                DatasourceBrowseItem {
                    kind: super::super::datasource_browse_support::DatasourceBrowseItemKind::Org,
                    depth: 0,
                    id: 0,
                    uid: String::new(),
                    name: "Main Org.".to_string(),
                    datasource_type: "org".to_string(),
                    access: String::new(),
                    url: String::new(),
                    is_default: false,
                    org: "Main Org.".to_string(),
                    org_id: "1".to_string(),
                    details: serde_json::Map::new(),
                    datasource_count: 1,
                },
                DatasourceBrowseItem {
                    kind: super::super::datasource_browse_support::DatasourceBrowseItemKind::Datasource,
                    depth: 1,
                    id: 9,
                    uid: "smoke-prom".to_string(),
                    name: "Smoke Prometheus".to_string(),
                    datasource_type: "prometheus".to_string(),
                    access: "proxy".to_string(),
                    url: "http://prom".to_string(),
                    is_default: false,
                    org: "Main Org.".to_string(),
                    org_id: "1".to_string(),
                    details: serde_json::Map::new(),
                    datasource_count: 0,
                },
            ],
        });
        state.select_last();
        state.last_search = Some(super::super::datasource_browse_state::SearchState {
            direction: super::super::datasource_browse_state::SearchDirection::Forward,
            query: "smoke".to_string(),
        });
        let line = summary_line(&state, false).to_string();
        assert!(line.contains("datasource 2/2") && line.contains("/smoke"));
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
        terminal
            .draw(|frame| render_datasource_browser_frame(frame, &mut state))
            .unwrap();
        let screen = terminal.backend().to_string();
        assert_eq!(screen.matches("http://prom").count(), 1);
        assert!(screen.contains("Review") && screen.contains("Esc/q exit"));
    }

    #[test]
    fn compact_details_fit_facts_and_keep_review_warnings_scrollable() {
        let mut doc = empty_document();
        doc.datasource_count = 1;
        doc.items.push(DatasourceBrowseItem {
            kind: super::super::datasource_browse_support::DatasourceBrowseItemKind::Datasource,
            depth: 1,
            id: 1,
            uid: "ops-db".into(),
            name: "Operations metrics".into(),
            datasource_type: "prometheus".into(),
            access: "proxy".into(),
            url: "http://example.invalid".into(),
            is_default: true,
            org: doc.org.clone(),
            org_id: doc.org_id.clone(),
            details: serde_json::from_value(serde_json::json!({"basicAuth": false})).unwrap(),
            datasource_count: 0,
        });
        let mut state = BrowserState::new(doc);
        let render = |state: &mut BrowserState, width, height| {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| render_datasource_browser_frame(frame, state))
                .unwrap();
            terminal.backend().to_string()
        };
        let wide = render(&mut state, 100, 28);
        assert!(wide.contains("Operations metrics │ prometheus"));
        let list = render(&mut state, 60, 18);
        assert!(list.contains("1/1") && list.contains("Tab  details"));
        state.focus_next_pane();
        let facts = render(&mut state, 60, 18);
        assert!(facts.contains("Facts 1/10") && facts.contains("Basic auth"));
        assert!(facts.contains("↑↓  scroll") && facts.contains("Tab  review"));
        assert!(facts.contains("No flagged settings") && !facts.contains("REVIEW "));
        state.document.items[0].details.insert(
            "secureJsonDataPlaceholders".into(),
            serde_json::json!({"password": "${secret:ops-password}"}),
        );
        state.focus_next_pane();
        state.scroll_detail_to_end();
        let review = render(&mut state, 60, 18);
        assert!(review.contains("Tab  list") && review.contains("Review 4/4"));
        assert!(review.contains("Secret review required"));
        assert!(review.contains("Secret blocker status") && review.contains("Esc/q exit"));
    }

    #[test]
    fn compact_empty_browser_preserves_exit_and_omits_write_actions() {
        let mut state = BrowserState::new(empty_document());
        let mut terminal = Terminal::new(TestBackend::new(60, 18)).unwrap();
        terminal
            .draw(|frame| render_datasource_browser_frame(frame, &mut state))
            .unwrap();
        let screen = terminal.backend().to_string();
        assert!(screen.contains("Esc/q exit") && screen.contains("No datasources"));
        assert!(!screen.contains("delete") && !screen.contains(" edit"));
    }

    #[test]
    fn shared_browser_info_lines_format_datasource_detail_rows() {
        let lines = crate::interactive_browser::browser_detail_info_lines(&[
            "UID: smoke-prom".to_string(),
            String::new(),
            "No colon row".to_string(),
        ])
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>();

        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("UID"));
        assert!(lines[0].contains("smoke-prom"));
        assert!(lines[1].contains("No colon row"));
    }

    #[test]
    fn review_lines_surface_secret_evidence_without_resolved_values() {
        let item = DatasourceBrowseItem {
            kind: super::super::datasource_browse_support::DatasourceBrowseItemKind::Datasource,
            depth: 1,
            id: 9,
            uid: "secure-prom".to_string(),
            name: "Secure Prometheus".to_string(),
            datasource_type: "prometheus".to_string(),
            access: "proxy".to_string(),
            url: "http://prom".to_string(),
            is_default: false,
            org: "Main Org.".to_string(),
            org_id: "1".to_string(),
            details: serde_json::json!({
                "secureJsonData": {
                    "password": "super-secret-value"
                }
            })
            .as_object()
            .unwrap()
            .clone(),
            datasource_count: 0,
        };

        let rendered = datasource_review_panel_lines(&item)
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(rendered.contains("Secret material"));
        assert!(rendered.contains("Secret review required"));
        assert!(rendered.contains("resolved credential values are never displayed"));
        assert!(!rendered.contains("super-secret-value"));
    }

    #[test]
    fn review_pane_formats_local_review_evidence_without_secret_values() {
        let item = DatasourceBrowseItem {
            kind: super::super::datasource_browse_support::DatasourceBrowseItemKind::Datasource,
            depth: 1,
            id: 9,
            uid: "secure-prom".to_string(),
            name: "Secure Prometheus".to_string(),
            datasource_type: "prometheus".to_string(),
            access: "proxy".to_string(),
            url: "http://prom".to_string(),
            is_default: false,
            org: "Main Org.".to_string(),
            org_id: "1".to_string(),
            details: serde_json::json!({
                "action": "would-update",
                "status": "ready",
                "matchBasis": "uid",
                "targetReadOnly": false,
                "changedFields": ["url", "jsonData"],
                "requiresSecretValues": true,
                "secureJsonData": {
                    "password": "super-secret-value"
                }
            })
            .as_object()
            .unwrap()
            .clone(),
            datasource_count: 0,
        };

        let rendered = datasource_review_panel_lines(&item)
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(rendered.contains("Review action"));
        assert!(rendered.contains("would-update"));
        assert!(rendered.contains("Review match"));
        assert!(rendered.contains("uid"));
        assert!(rendered.contains("Review changed fields"));
        assert!(rendered.contains("jsonData, url"));
        assert!(rendered.contains("Review requires secret values"));
        assert!(!rendered.contains("super-secret-value"));
    }

    #[test]
    fn shared_browser_review_lines_format_datasource_review_rows() {
        let lines = crate::interactive_browser::browser_review_info_lines(&[
            "Review action: would-update".to_string(),
            "Review required: true".to_string(),
            "plain review note".to_string(),
        ])
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>();

        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("Review action"));
        assert!(lines[0].contains("would-update"));
        assert!(lines[1].contains("Review required"));
        assert!(lines[1].contains("true"));
        assert!(lines[2].contains("plain review note"));
    }

    #[test]
    fn datasource_review_panel_does_not_keep_generic_build_review_wrapper() {
        let source = render_sources();
        let wrapper_signature = format!("{}{}(", "fn ", "build_review_lines");
        assert!(
            !source.contains(&wrapper_signature),
            "datasource browse review rendering should use a domain-specific panel builder name \
             instead of carrying a generic build_review_lines helper-drift candidate"
        );
    }
}
