//! Interactive browse workflows and terminal-driven state flow for Access entities.

use crate::tui_shell;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState};
use serde_json::{Map, Value};

use super::team_browse_dialog::{
    render_delete_prompt, render_member_remove_prompt, render_search_prompt,
};
use super::team_browse_state::{row_kind, BrowserState, PaneFocus};
use super::TeamBrowseArgs;
use crate::access::render::map_get_text;
use crate::interactive_browser::browser_detail_info_line;

pub(super) fn render_frame(
    frame: &mut ratatui::Frame,
    state: &mut BrowserState,
    args: &TeamBrowseArgs,
) {
    let local = args.input_dir.is_some();
    let list_focused = state.focus == PaneFocus::List;
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .split(frame.area());
    let [list_area, detail_area] = tui_shell::browser_panes(outer[1], list_focused, 42);
    state.page = tui_shell::PageStep::bordered(detail_area);
    let source = args
        .input_dir
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| crate::common::safe_origin(&args.common.url));
    frame.render_widget(
        tui_shell::browser_header(
            outer[0].width,
            "Team Browser",
            local,
            Line::from(format!("Teams {}  {source}", state.team_rows.len())),
        ),
        outer[0],
    );

    if !list_area.is_empty() {
        let list = List::new(build_list_items(
            &state.rows,
            state.show_numbers,
            usize::from(list_area.width.saturating_sub(4)),
        ))
        .block(tui_shell::pane_block(
            "Teams",
            list_focused,
            Color::LightBlue,
            Color::Reset,
        ))
        .highlight_symbol(if list_focused { "▌ " } else { "  " })
        .highlight_style(tui_shell::selection_style(list_focused));
        frame.render_stateful_widget(list, list_area, &mut state.list_state);
    }
    if !detail_area.is_empty() {
        render_detail_panel(frame, detail_area, state);
    }

    let controls = controls(state, args);
    let selection;
    let status = if state.status.is_empty() {
        selection = match state.list_state.selected() {
            Some(index) => format!("Row {} of {}", index + 1, state.rows.len()),
            None => "No teams".to_string(),
        };
        &selection
    } else {
        &state.status
    };
    frame.render_widget(
        tui_shell::browser_footer(outer[2].width, &controls, status),
        outer[2],
    );

    if let Some(edit) = state.pending_edit.as_ref() {
        edit.render(frame);
    }
    if state.pending_delete {
        render_delete_prompt(frame, state.selected_row());
    }
    if state.pending_member_remove {
        render_member_remove_prompt(frame, state.selected_member_row());
    }
    if let Some(search) = state.pending_search.as_ref() {
        render_search_prompt(frame, search);
    }
}

fn build_list_items(
    rows: &[Map<String, Value>],
    show_numbers: bool,
    width: usize,
) -> Vec<ListItem<'static>> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let mut spans = Vec::new();
            if show_numbers {
                spans.push(Span::styled(
                    format!("{:>2}. ", index + 1),
                    Style::default().fg(Color::DarkGray),
                ));
            }
            let expanded = map_get_text(row, "expanded") == "true";
            match row_kind(row) {
                "member" => {
                    spans.push(tui_shell::muted("  └─ "));
                    spans.push(Span::raw(map_get_text(row, "memberIdentity")));
                    spans.push(tui_shell::muted(format!(
                        "  {}",
                        map_get_text(row, "memberRole")
                    )));
                }
                _ => {
                    spans.push(tui_shell::muted(if expanded { "▼ " } else { "▶ " }));
                    let count = tui_shell::muted(format!(
                        "  {} members",
                        blank_dash(&map_get_text(row, "memberCount"))
                    ));
                    spans.push(Span::raw(blank_dash(&map_get_text(row, "name")).to_owned()));
                    let available = width.saturating_sub(count.width());
                    if available >= 14 {
                        spans = tui_shell::fit_line(Line::from(spans), available).spans;
                        spans.push(count);
                    }
                }
            }
            ListItem::new(tui_shell::fit_line(Line::from(spans), width))
        })
        .collect()
}

fn render_detail_panel(frame: &mut ratatui::Frame, area: Rect, state: &BrowserState) {
    let focused = state.focus == PaneFocus::Facts;
    let (title, lines) = match state.selected_row() {
        Some(row) if row_kind(row) == "member" => (
            "Member",
            vec![
                if map_get_text(row, "memberLogin").is_empty() {
                    browser_detail_info_line("Identity", &map_get_text(row, "memberIdentity"), "-")
                } else {
                    browser_detail_info_line("Login", &map_get_text(row, "memberLogin"), "-")
                },
                browser_detail_info_line("Email", &map_get_text(row, "memberEmail"), "-"),
                browser_detail_info_line("Name", &map_get_text(row, "memberName"), "-"),
                browser_detail_info_line("Role", &map_get_text(row, "memberRole"), "-"),
                browser_detail_info_line("Team", &map_get_text(row, "parentTeamName"), "-"),
                browser_detail_info_line("Team ID", &map_get_text(row, "parentTeamId"), "-"),
                browser_detail_info_line("Row Kind", "team-member", "-"),
            ],
        ),
        Some(row) => ("Team", team_detail_lines(row)),
        None => ("Details", vec![Line::from("No team selected.")]),
    };
    let width = usize::from(area.width.saturating_sub(if focused { 4 } else { 2 }));
    let list = List::new(
        lines
            .into_iter()
            .map(|line| tui_shell::fit_line(line, width)),
    )
    .block(tui_shell::pane_block(
        title,
        focused,
        Color::LightBlue,
        Color::Reset,
    ))
    .highlight_symbol("▌ ")
    .highlight_style(tui_shell::selection_style(focused));
    let mut cursor = ListState::default().with_selected(focused.then_some(state.detail_cursor));
    frame.render_stateful_widget(list, area, &mut cursor);
}

fn team_detail_lines(row: &Map<String, Value>) -> Vec<Line<'static>> {
    vec![
        browser_detail_info_line("ID", &map_get_text(row, "id"), "-"),
        browser_detail_info_line("Name", &map_get_text(row, "name"), "-"),
        browser_detail_info_line("Email", &map_get_text(row, "email"), "-"),
        browser_detail_info_line("Member Count", &map_get_text(row, "memberCount"), "-"),
        browser_detail_info_line("Members", &map_get_text(row, "members"), "-"),
    ]
}

fn controls(state: &BrowserState, args: &TeamBrowseArgs) -> Vec<(&'static str, &'static str)> {
    if state.pending_edit.is_some() {
        return vec![
            ("Esc", "cancel"),
            ("Ctrl+S", "save"),
            ("Tab", "next field"),
            ("Ctrl+X", "close"),
        ];
    }
    if state.pending_search.is_some() {
        return vec![];
    }
    if state.pending_delete || state.pending_member_remove {
        return vec![("n/Esc/q", "cancel"), ("y", "confirm")];
    }
    if state.focus == PaneFocus::Facts {
        return vec![
            ("Esc/q", "exit"),
            ("Tab", "list"),
            ("↑↓", "scroll"),
            ("Home/End", "first/last"),
        ];
    }
    let mut keys = vec![
        ("Esc/q", "exit"),
        ("Tab", "details"),
        ("↑↓", "move"),
        ("/?", "search"),
    ];
    let local = args.input_dir.is_some();
    if let Some(row) = state.selected_row() {
        let child = row_kind(row) == "member";
        if child || map_get_text(row, "expanded") == "true" {
            keys.push(("Left", "collapse"));
        } else {
            keys.push(("Enter", "expand"));
        }
        if !local {
            if child {
                keys.push(("r/d", "remove membership"));
                let admin = map_get_text(row, "memberRole").eq_ignore_ascii_case("admin");
                keys.push(("a", if admin { "revoke admin" } else { "grant admin" }));
            } else {
                keys.extend([("e", "edit"), ("d", "delete")]);
            }
        }
    }
    if !local {
        keys.push(("g", "users"));
    }
    keys.push(("c", "toggle all"));
    keys.extend([("l", "refresh"), ("n", "repeat"), ("i", "numbers")]);
    keys
}

fn blank_dash(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "-"
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn team_browse_render_does_not_wrap_shared_detail_info_lines() {
        let source = include_str!("team_browse_render.rs");
        let wrapper_signature = format!("{}{}(", "fn ", "detail_line");
        assert!(
            !source.contains(&wrapper_signature),
            "team_browse_render.rs should call browser_detail_info_line directly instead of \
             carrying a local detail_line delegate wrapper"
        );
    }

    use super::*;
    use crate::access::CommonCliArgs;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::{Map, Value};

    fn args() -> TeamBrowseArgs {
        TeamBrowseArgs {
            common: CommonCliArgs {
                profile: None,
                url: "http://127.0.0.1:3000".to_string(),
                api_token: Some("token".to_string()),
                username: None,
                password: None,
                prompt_password: false,
                prompt_token: false,
                org_id: None,
                timeout: 30,
                verify_ssl: false,
                insecure: false,
                ca_cert: None,
            },
            input_dir: None,
            local: false,
            run: None,
            run_id: None,
            query: None,
            name: None,
            with_members: true,
            page: 1,
            per_page: 100,
        }
    }

    fn state() -> BrowserState {
        BrowserState::new(vec![Map::from_iter(vec![
            ("id".to_string(), Value::String("7".to_string())),
            (
                "name".to_string(),
                Value::String("platform-ops".to_string()),
            ),
            (
                "email".to_string(),
                Value::String("platform@example.com".to_string()),
            ),
            ("memberCount".to_string(), Value::String("2".to_string())),
        ])])
    }

    fn state_with_selected_member() -> BrowserState {
        let mut state = BrowserState::new(vec![Map::from_iter(vec![
            ("id".to_string(), Value::String("7".to_string())),
            (
                "name".to_string(),
                Value::String("platform-ops".to_string()),
            ),
            (
                "memberRows".to_string(),
                Value::Array(vec![Value::Object(Map::from_iter(vec![
                    (
                        "memberIdentity".to_string(),
                        Value::String("alice".to_string()),
                    ),
                    (
                        "memberLogin".to_string(),
                        Value::String("alice".to_string()),
                    ),
                    (
                        "memberEmail".to_string(),
                        Value::String("alice@example.com".to_string()),
                    ),
                    (
                        "memberRole".to_string(),
                        Value::String("Member".to_string()),
                    ),
                ]))]),
            ),
        ])]);
        state.expand_selected();
        state.select_index(1);
        state
    }

    #[test]
    fn team_delete_confirmation_renders_as_dialog_overlay() {
        let mut state = state();
        state.pending_delete = true;
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Delete team"));
        assert!(screen.contains("Confirm: y"));
        assert!(screen.contains("Cancel: n/Esc/q"));
        assert!(!screen.contains("Press y to confirm delete."));
        assert!(!screen.contains("Delete Preview"));
    }

    #[test]
    fn member_remove_confirmation_renders_as_dialog_overlay() {
        let mut state = state_with_selected_member();
        state.pending_member_remove = true;
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Remove membership"));
        assert!(screen.contains("Remove member alice from team platform-ops"));
        assert!(screen.contains("Confirm: y"));
        assert!(screen.contains("Cancel: n/Esc/q"));
        assert!(!screen.contains("Press y to confirm removal."));
    }

    #[test]
    fn team_footer_uses_combined_exit_label() {
        let keys = controls(&state(), &args());
        assert_eq!(keys.first(), Some(&("Esc/q", "exit")));
    }

    #[test]
    fn long_team_name_keeps_member_count() {
        let mut state = BrowserState::new(vec![Map::from_iter([
            ("name".to_string(), Value::String("核心服務".repeat(12))),
            ("memberCount".to_string(), Value::String("17".to_string())),
        ])]);
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
        terminal
            .draw(|frame| render_frame(frame, &mut state, &args()))
            .unwrap();
        assert!(format!("{}", terminal.backend()).contains("…  17 members"));
    }

    #[test]
    fn team_pane_switch_keeps_status_and_shows_only_detail_navigation() {
        use super::super::team_browse_dispatch::handle_normal_key;
        use crossterm::event::{KeyCode, KeyEvent};

        let args = args();
        let mut state = state();
        state.status = "Search cancelled.".into();
        for code in [KeyCode::Tab, KeyCode::BackTab] {
            handle_normal_key(
                &mut |_, _, _, _| panic!("unexpected request"),
                &args,
                &mut state,
                &KeyEvent::from(code),
            )
            .unwrap();
            assert_eq!(state.status, "Search cancelled.");
            let keys = controls(&state, &args);
            if code == KeyCode::Tab {
                assert!(keys.contains(&("↑↓", "scroll")));
                assert!(!keys.contains(&("d", "delete")));
                assert!(!keys.contains(&("e", "edit")));
            } else {
                assert!(keys.contains(&("Tab", "details")));
                assert!(keys.contains(&("e", "edit")));
            }
        }
    }

    #[test]
    fn local_team_browser_keeps_exit_and_hides_live_actions() {
        let mut args = args();
        args.input_dir = Some("bundle".into());
        for (width, height) in [(60, 18), (100, 28)] {
            let mut state = state();
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            for focus in [PaneFocus::List, PaneFocus::Facts] {
                state.focus = focus;
                terminal
                    .draw(|frame| render_frame(frame, &mut state, &args))
                    .unwrap();
                let screen = format!("{}", terminal.backend());
                assert_eq!(screen.matches("READ-ONLY").count(), 1);
                assert!(screen.contains("Esc/q exit"));
                assert!(screen.contains("Row 1 of 1"));
                if focus == PaneFocus::List {
                    assert!(screen.contains("Tab  details"));
                    assert!(screen.contains("/?  search"));
                    assert!(screen.contains("Enter"));
                } else {
                    assert!(screen.contains("Tab  list"));
                    assert!(screen.contains("↑↓  scroll"));
                    assert!(!screen.contains("toggle all"));
                    assert!(!screen.contains("numbers"));
                }
                assert!(screen.contains("platform-ops"));
                assert_eq!(
                    screen.matches("platform@example.com").count(),
                    usize::from(width >= 90 || focus == PaneFocus::Facts)
                );
                for label in ["edit", "delete", "live-only", "remove membership"] {
                    assert!(!screen.contains(label));
                }
                assert!(controls(&state, &args)
                    .iter()
                    .all(|(k, _)| !matches!(*k, "e" | "d" | "g" | "v" | "a" | "r/d")));
            }
        }
    }

    #[test]
    fn team_controls_follow_selection_and_source() {
        let mut args = args();
        assert!(controls(&state(), &args).contains(&("d", "delete")));
        let member = state_with_selected_member();
        let keys = controls(&member, &args);
        assert!(keys.contains(&("r/d", "remove membership")));
        assert!(keys.contains(&("a", "grant admin")));
        assert!(!keys.contains(&("d", "delete")));
        args.input_dir = Some("bundle".into());
        assert!(controls(&member, &args)
            .iter()
            .all(|(k, _)| !matches!(*k, "a" | "r/d" | "g")));
    }

    #[test]
    fn team_browser_renders_in_sixty_by_ten_terminal() {
        let mut state = state();
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Team Browser"));
        assert!(screen.contains("platform-ops"));
    }

    #[test]
    fn team_delete_modal_remains_visible_in_sixty_by_ten_terminal() {
        let mut state = state();
        state.pending_delete = true;
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Delete team"));
        assert!(screen.contains("Confirm: y"));
    }
}
