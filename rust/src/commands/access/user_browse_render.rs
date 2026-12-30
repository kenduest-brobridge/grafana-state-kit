//! Interactive browse workflows and terminal-driven state flow for Access entities.

use crate::tui_shell;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState};
use serde_json::{Map, Value};

use crate::access::render::{map_get_text, user_scope_text};
use crate::interactive_browser::browser_detail_info_line;

use super::user_browse_dialog::{render_delete_prompt, render_remove_prompt, render_search_prompt};
use super::user_browse_state::{row_kind, BrowserState, DisplayMode, PaneFocus};
use super::UserBrowseArgs;

fn team_count(row: &Map<String, Value>) -> usize {
    match row.get("teams") {
        Some(Value::Array(values)) => values.iter().filter_map(Value::as_str).count(),
        Some(Value::String(text)) if !text.trim().is_empty() => text.split(',').count(),
        _ => 0,
    }
}

pub(super) fn render_frame(
    frame: &mut ratatui::Frame,
    state: &mut BrowserState,
    args: &UserBrowseArgs,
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
    let grouped = state.display_mode == DisplayMode::OrgMemberships;
    let mode = if grouped { "memberships" } else { "accounts" };
    frame.render_widget(
        tui_shell::browser_header(
            outer[0].width,
            "User Browser",
            local || grouped,
            Line::from(format!("{} {mode}  {source}", user_scope_text(&args.scope))),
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
            &format!("Users · {} rows", state.rows.len()),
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
            None => "No users".to_string(),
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
        render_remove_prompt(frame, state.selected_row());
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
                "org" => {
                    spans.push(tui_shell::accent(
                        map_get_text(row, "orgName"),
                        Color::LightBlue,
                    ));
                    spans.push(tui_shell::muted(format!(
                        "  {} users",
                        map_get_text(row, "memberCount")
                    )));
                }
                "team" => {
                    spans.push(tui_shell::muted("  └─ "));
                    spans.push(Span::raw(map_get_text(row, "teamName")));
                }
                kind => {
                    let prefix = if kind == "member" {
                        "  "
                    } else if expanded {
                        "▼ "
                    } else {
                        "▶ "
                    };
                    spans.push(tui_shell::muted(prefix));
                    let login = map_get_text(row, "login");
                    spans.push(Span::raw(if login.is_empty() {
                        blank_dash(&map_get_text(row, "email")).to_owned()
                    } else {
                        login
                    }));
                    if map_get_text(row, "grafanaAdmin") == "true" {
                        spans.push(tui_shell::accent("  Server admin", Color::Yellow));
                    }
                    if kind == "member" {
                        spans.push(tui_shell::muted(format!(
                            "  {}",
                            map_get_text(row, "orgRole")
                        )));
                    } else {
                        spans.push(tui_shell::muted(format!("  {} teams", team_count(row))));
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
        Some(row) if row_kind(row) == "org" => (
            "Organization",
            vec![
                browser_detail_info_line("Org Name", &map_get_text(row, "orgName"), "-"),
                browser_detail_info_line("Org ID", &map_get_text(row, "orgId"), "-"),
                browser_detail_info_line("Users", &map_get_text(row, "memberCount"), "-"),
                browser_detail_info_line("Mode", "org-grouped memberships", "-"),
            ],
        ),
        Some(row) if row_kind(row) == "team" => (
            "Membership",
            vec![
                browser_detail_info_line("Team", &map_get_text(row, "teamName"), "-"),
                browser_detail_info_line("Team ID", &map_get_text(row, "parentTeamId"), "-"),
                browser_detail_info_line("User", &map_get_text(row, "parentLogin"), "-"),
                browser_detail_info_line("User ID", &map_get_text(row, "parentUserId"), "-"),
            ],
        ),
        Some(row) => ("User", user_detail_lines(row)),
        None => ("Details", vec![Line::from("No user selected.")]),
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

fn user_detail_lines(row: &Map<String, Value>) -> Vec<Line<'static>> {
    let user_id = {
        let value = map_get_text(row, "userId");
        if value.is_empty() {
            map_get_text(row, "id")
        } else {
            value
        }
    };
    vec![
        browser_detail_info_line("ID", &user_id, "-"),
        browser_detail_info_line("Login", &map_get_text(row, "login"), "-"),
        browser_detail_info_line("Email", &map_get_text(row, "email"), "-"),
        browser_detail_info_line("Name", &map_get_text(row, "name"), "-"),
        browser_detail_info_line("Org", &map_get_text(row, "orgName"), "-"),
        browser_detail_info_line("Org Role", &map_get_text(row, "orgRole"), "-"),
        browser_detail_info_line("Role Summary", &map_get_text(row, "roleSummary"), "-"),
        browser_detail_info_line("Grafana Admin", &map_get_text(row, "grafanaAdmin"), "-"),
        browser_detail_info_line(
            "Org Memberships",
            &map_get_text(row, "orgMembershipCount"),
            "-",
        ),
        browser_detail_info_line("Scope", &map_get_text(row, "scope"), "-"),
        browser_detail_info_line("Identity Scope", &map_get_text(row, "accountScope"), "-"),
        browser_detail_info_line("Cross Orgs", &map_get_text(row, "crossOrgMemberships"), "-"),
        browser_detail_info_line("Teams", &map_get_text(row, "teams"), "-"),
    ]
}

fn controls(state: &BrowserState, args: &UserBrowseArgs) -> Vec<(&'static str, &'static str)> {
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
    let grouped = state.display_mode == DisplayMode::OrgMemberships;
    if let Some(row) = state.selected_row() {
        let child = row_kind(row) == "team";
        if !grouped {
            if child || map_get_text(row, "expanded") == "true" {
                keys.push(("Left", "collapse"));
            } else {
                keys.push(("Enter", "expand"));
            }
        }
        if !local && !grouped {
            if child {
                keys.push(("r/d", "remove membership"));
            } else {
                keys.extend([("e", "edit"), ("d", "delete")]);
            }
        }
    }
    if !local {
        if args.scope == crate::access::Scope::Global {
            keys.push(("v", "view"));
        }
        keys.push(("g", "teams"));
    }
    if !grouped {
        keys.push(("c", "toggle all"));
    }
    keys.extend([("l", "refresh"), ("n", "repeat"), ("i", "numbers")]);
    keys
}

fn blank_dash(value: &str) -> &str {
    if value.is_empty() {
        "-"
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{CommonCliArgs, Scope};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn user_browse_render_does_not_wrap_shared_detail_info_lines() {
        let source = include_str!("user_browse_render.rs");
        let wrapper_signature = format!("{}{}(", "fn ", "detail_line");
        assert!(
            !source.contains(&wrapper_signature),
            "user_browse_render.rs should call browser_detail_info_line directly instead of \
             carrying a local detail_line delegate wrapper"
        );
    }

    fn args() -> UserBrowseArgs {
        UserBrowseArgs {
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
            scope: Scope::Global,
            all_orgs: false,
            current_org: false,
            query: None,
            login: None,
            email: None,
            org_role: None,
            grafana_admin: None,
            with_teams: true,
            page: 1,
            per_page: 100,
        }
    }

    fn state() -> BrowserState {
        BrowserState::new(
            vec![Map::from_iter(vec![
                ("id".to_string(), Value::String("7".to_string())),
                ("login".to_string(), Value::String("alice".to_string())),
                (
                    "email".to_string(),
                    Value::String("alice@example.com".to_string()),
                ),
            ])],
            DisplayMode::GlobalAccounts,
        )
    }

    #[test]
    fn user_pane_switch_keeps_status_and_shows_only_detail_navigation() {
        use super::super::user_browse_dispatch::handle_normal_key;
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
    fn local_user_browser_keeps_exit_and_hides_live_actions() {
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
                assert!(screen.contains("alice"));
                assert_eq!(
                    screen.matches("alice@example.com").count(),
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
    fn user_grouped_view_offers_switch_but_no_mutations() {
        let args = args();
        let mut state = state();
        assert!(controls(&state, &args).contains(&("e", "edit")));
        state.display_mode = DisplayMode::OrgMemberships;
        let keys = controls(&state, &args);
        assert!(keys.contains(&("v", "view")));
        assert!(keys
            .iter()
            .all(|(k, _)| !matches!(*k, "e" | "d" | "c" | "Enter" | "r/d")));
    }

    #[test]
    fn user_browser_renders_in_sixty_by_ten_terminal() {
        let mut state = state();
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("User Browser"));
        assert!(screen.contains("alice"));
    }

    #[test]
    fn user_delete_modal_remains_visible_in_sixty_by_ten_terminal() {
        let mut state = state();
        state.pending_delete = true;
        let args = args();
        let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();

        terminal
            .draw(|frame| render_frame(frame, &mut state, &args))
            .unwrap();

        let screen = format!("{}", terminal.backend());
        assert!(screen.contains("Delete user"));
        assert!(screen.contains("Confirm: y"));
    }
}
