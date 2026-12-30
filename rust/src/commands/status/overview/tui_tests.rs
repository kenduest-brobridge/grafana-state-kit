use super::*;
use crate::overview::OverviewSectionFact;
use crate::overview::OverviewSummary;
use crate::project_status::{ProjectDomainStatus, ProjectStatus, ProjectStatusOverall};
use ratatui::Terminal;

fn test_section(kind: &str, label: &str, subtitle: &str) -> OverviewSection {
    OverviewSection {
        artifact_index: 0,
        kind: kind.to_string(),
        label: label.to_string(),
        subtitle: subtitle.to_string(),
        views: vec![OverviewSectionView {
            label: "Summary".to_string(),
            items: vec![OverviewSectionItem {
                kind: "test".to_string(),
                title: label.to_string(),
                meta: "meta".to_string(),
                facts: vec![],
                details: vec![],
            }],
        }],
    }
}

fn search_document() -> OverviewDocument {
    OverviewDocument {
        kind: "grafana-utils-overview".to_string(),
        schema_version: 1,
        tool_version: crate::common::TOOL_VERSION.to_string(),
        discovery: None,
        summary: OverviewSummary::default(),
        project_status: ProjectStatus {
            schema_version: 1,
            tool_version: crate::common::TOOL_VERSION.to_string(),
            discovery: None,
            scope: "staged-only".to_string(),
            overall: ProjectStatusOverall {
                status: "ready".to_string(),
                domain_count: 1,
                present_count: 1,
                blocked_count: 0,
                blocker_count: 0,
                warning_count: 0,
                freshness: Default::default(),
            },
            domains: vec![ProjectDomainStatus {
                id: "dashboard".to_string(),
                scope: "staged".to_string(),
                mode: "artifact-summary".to_string(),
                status: "ready".to_string(),
                reason_code: "ready".to_string(),
                primary_count: 1,
                blocker_count: 0,
                warning_count: 0,
                source_kinds: vec!["dashboard-export".to_string()],
                signal_keys: vec![],
                blockers: vec![],
                warnings: vec![],
                next_actions: vec![],
                freshness: Default::default(),
            }],
            top_blockers: vec![],
            next_actions: vec![],
        },
        artifacts: vec![],
        selected_section_index: 0,
        sections: vec![OverviewSection {
            artifact_index: 0,
            kind: "dashboard-export".to_string(),
            label: "Dashboard export".to_string(),
            subtitle: "dashboards=3".to_string(),
            views: vec![OverviewSectionView {
                label: "Current".to_string(),
                items: vec![
                    OverviewSectionItem {
                        kind: "dashboard".to_string(),
                        title: "Alpha blocker".to_string(),
                        meta: "status=blocked".to_string(),
                        facts: vec![OverviewSectionFact {
                            label: "uid".to_string(),
                            value: "alpha".to_string(),
                        }],
                        details: vec!["owner=platform".to_string()],
                    },
                    OverviewSectionItem {
                        kind: "dashboard".to_string(),
                        title: "Beta ready".to_string(),
                        meta: "status=ready".to_string(),
                        facts: vec![OverviewSectionFact {
                            label: "uid".to_string(),
                            value: "beta".to_string(),
                        }],
                        details: vec!["owner=ops".to_string()],
                    },
                    OverviewSectionItem {
                        kind: "warning".to_string(),
                        title: "Gamma blocker".to_string(),
                        meta: "status=blocked".to_string(),
                        facts: vec![OverviewSectionFact {
                            label: "uid".to_string(),
                            value: "gamma".to_string(),
                        }],
                        details: vec!["owner=platform".to_string()],
                    },
                ],
            }],
        }],
    }
}

pub(crate) fn test_document() -> OverviewDocument {
    OverviewDocument {
        kind: "grafana-utils-overview".to_string(),
        schema_version: 1,
        tool_version: crate::common::TOOL_VERSION.to_string(),
        discovery: None,
        summary: OverviewSummary::default(),
        project_status: ProjectStatus {
            schema_version: 1,
            tool_version: crate::common::TOOL_VERSION.to_string(),
            discovery: None,
            scope: "staged-only".to_string(),
            overall: ProjectStatusOverall {
                status: "blocked".to_string(),
                domain_count: 6,
                present_count: 2,
                blocked_count: 1,
                blocker_count: 2,
                warning_count: 0,
                freshness: Default::default(),
            },
            domains: vec![
                ProjectDomainStatus {
                    id: "dashboard".to_string(),
                    scope: "staged".to_string(),
                    mode: "artifact-summary".to_string(),
                    status: "ready".to_string(),
                    reason_code: "ready".to_string(),
                    primary_count: 1,
                    blocker_count: 0,
                    warning_count: 0,
                    source_kinds: vec!["dashboard-export".to_string()],
                    signal_keys: vec!["summary.dashboardCount".to_string()],
                    blockers: vec![],
                    warnings: vec![],
                    next_actions: vec![],
                    freshness: Default::default(),
                },
                ProjectDomainStatus {
                    id: "sync".to_string(),
                    scope: "staged".to_string(),
                    mode: "artifact-summary".to_string(),
                    status: "blocked".to_string(),
                    reason_code: "blocked-by-blockers".to_string(),
                    primary_count: 1,
                    blocker_count: 2,
                    warning_count: 0,
                    source_kinds: vec!["sync-summary".to_string()],
                    signal_keys: vec!["summary.blockingCount".to_string()],
                    blockers: vec![],
                    warnings: vec![],
                    next_actions: vec![
                        "resolve sync workflow blockers in the fixed order: sync, provider, secret-placeholder, alert-artifact".to_string(),
                    ],
                    freshness: Default::default(),
                },
            ],
            top_blockers: vec![],
            next_actions: vec![],
        },
        artifacts: vec![],
        selected_section_index: 0,
        sections: vec![
            test_section("dashboard-export", "Dashboard export", "dashboards=1"),
            test_section("bundle-preflight", "Sync bundle preflight", "blocking=2"),
        ],
    }
}

#[test]
fn overview_tui_starts_on_items_so_arrow_keys_move_rows_immediately() {
    let mut state = OverviewWorkbenchState::new(search_document());

    assert_eq!(state.focus, OverviewPane::Items);
    assert_eq!(state.item_state.selected(), Some(0));

    if state.focus == OverviewPane::Items {
        state.move_item_selection(1);
    }

    assert_eq!(state.item_state.selected(), Some(1));
}

#[test]
fn project_home_is_available_and_hands_off_to_first_blocked_section() {
    let mut state = OverviewWorkbenchState::new(test_document());

    assert_eq!(state.focus, OverviewPane::Items);
    assert_eq!(
        state.project_home_target_label().as_deref(),
        Some("Sync bundle preflight")
    );

    state.focus_project_home();
    assert_eq!(state.focus, OverviewPane::ProjectHome);
    state.focus_next();
    assert_eq!(state.focus, OverviewPane::Sections);
    state.focus_previous();
    assert_eq!(state.focus, OverviewPane::ProjectHome);

    state.handoff_from_home();
    assert_eq!(state.focus, OverviewPane::Sections);
    assert_eq!(state.section_state.selected(), Some(1));
    assert_eq!(
        state
            .current_section()
            .map(|section| section.label.as_str()),
        Some("Sync bundle preflight")
    );
}

#[test]
fn project_home_lines_surface_status_and_next_action() {
    let state = OverviewWorkbenchState::new(test_document());
    let lines = state.project_home_lines().join("\n");

    assert!(lines.contains("Overall: blocked (staged-only)"));
    assert!(lines.contains("Domains present: 2/6  Blocked domains: 1"));
    assert!(lines.contains("Recommended handoff section: Sync bundle preflight"));
    assert!(lines.contains("Top action: sync status=blocked reason=blocked-by-blockers"));
    assert!(lines.contains("Next action: resolve sync workflow blockers in the fixed order: sync, provider, secret-placeholder, alert-artifact"));
    assert!(!lines.contains("Navigation: Enter hands off from Home"));
    assert!(lines.contains("Domains: dashboard=ready | sync=blocked"));
}

fn render(state: &mut OverviewWorkbenchState, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| overview_tui_render::render_overview_frame(frame, state))
        .unwrap();
    format!("{}", terminal.backend())
}

#[test]
fn overview_keeps_view_position_when_the_view_list_is_hidden() {
    let mut doc = search_document();
    let views = &mut doc.sections[0].views;
    views.resize(3, views[0].clone());
    let mut state = OverviewWorkbenchState::new(doc);
    for width in [60, 100, 139] {
        assert!(render(&mut state, width, 18).contains("View 1/3"));
    }
    state.move_view_selection(1);
    state.focus_next();
    assert!(render(&mut state, 60, 18).contains("View 2/3"));
    assert!(render(&mut state, 140, 18).contains("Views 2/3"));
    assert!(!render(&mut state, 140, 18).contains("View 2/3"));
}

#[test]
fn incomplete_status_with_all_domains_present_keeps_warning_and_blocker_counts() {
    let mut doc = search_document();
    doc.project_status.overall.status = "partial".into();
    doc.project_status.domains[0].status = "unknown".into();
    doc.project_status.overall.warning_count = 1;
    let mut state = OverviewWorkbenchState::new(doc);
    let screen = render(&mut state, 60, 18);
    assert!(screen.contains("Incomplete  0 blockers  1 warning"));
    assert!(!screen.contains("Domains 1/1"));
    state.document.project_status.overall.domain_count = 3;
    assert!(render(&mut state, 60, 18).contains("Domains 1/3"));
    state.document.project_status.overall.domain_count = 1;
    state.focus_project_home();
    let home = render(&mut state, 60, 18);
    assert!(home.contains("Domains present: 1/1"));
    assert!(home.contains("dashboard=unknown"));
}

#[test]
fn overview_follows_focus_at_each_terminal_width() {
    for (width, height) in [(60, 18), (80, 24), (100, 28), (110, 28), (145, 36)] {
        let mut state = OverviewWorkbenchState::new(test_document());
        let screen = render(&mut state, width, height);
        assert!(screen.contains("Overview"));
        assert!(screen.contains("READ-ONLY"));
        assert!(screen.contains("blocked"));
        assert!(screen.contains("2 blockers"));
        assert!(screen.contains("Esc/q exit"));
        assert!(screen.contains("search"));
        assert!(!screen.contains("idle"));
        assert!(screen.contains("Items 1/1"));
        assert_eq!(screen.contains("Details  line"), width >= 90);
        assert_eq!(screen.contains("Sections 1/2"), width >= 140);
        assert_eq!(screen.contains("Views 1/1"), width >= 140);

        state.focus_next();
        let screen = render(&mut state, width, height);
        assert!(screen.contains("Details  line"));
        assert_eq!(screen.contains("Items 1/1"), width >= 90);

        state.focus_project_home();
        let screen = render(&mut state, width, height);
        assert!(screen.contains("Project Home"));
        assert!(screen.contains("Recommended handoff section: Sync bundle preflight"));
        assert!(screen.contains("resolve sync workflow blockers"));
        assert!(screen.contains("open handoff"));

        state.handoff_from_home();
        let screen = render(&mut state, width, height);
        assert!(screen.contains("Sections 2/2"));
        assert_eq!(screen.contains("Views 1/1"), width >= 90);
        assert_eq!(screen.contains("Items 1/1"), width >= 140);
        state.focus_next();
        assert!(render(&mut state, width, height).contains("Views 1/1"));
    }
}

#[test]
fn search_prompt_submit_and_cancel_update_local_search_state() {
    let mut state = OverviewWorkbenchState::new(search_document());

    state.start_search(SearchDirection::Forward);
    assert_eq!(
        state.pending_search,
        Some(SearchPromptState {
            direction: SearchDirection::Forward,
            query: String::new(),
        })
    );
    assert_eq!(
        state.search_status,
        "Search forward within the current view items."
    );

    for ch in ['b', 'l', 'o', 'c', 'k'] {
        state.handle_search_key(KeyCode::Char(ch));
    }
    assert_eq!(
        state
            .pending_search
            .as_ref()
            .map(|search| search.query.as_str()),
        Some("block")
    );

    state.handle_search_key(KeyCode::Enter);
    assert_eq!(state.pending_search, None);
    assert_eq!(state.item_state.selected(), Some(0));
    assert_eq!(
        state.last_search,
        Some(SearchState {
            direction: SearchDirection::Forward,
            query: "block".to_string(),
        })
    );
    assert_eq!(
        state.search_status,
        "Matched 'block' at item 1 of 3 in the current view."
    );

    state.start_search(SearchDirection::Backward);
    state.handle_search_key(KeyCode::Esc);
    assert_eq!(state.pending_search, None);
    assert_eq!(state.search_status, "Cancelled status overview search.");
}

#[test]
fn overview_keeps_unique_summary_but_does_not_duplicate_facts() {
    let mut doc = search_document();
    let state = OverviewWorkbenchState::new(doc.clone());
    assert!(state
        .current_detail_lines()
        .contains(&("Summary", "status=blocked")));
    doc.sections[0].views[0].items[0].meta = "uid=alpha".into();
    let state = OverviewWorkbenchState::new(doc);
    let lines = state.current_detail_lines();
    assert!(lines.contains(&("uid", "alpha")));
    assert!(!lines.iter().any(|(label, _)| *label == "Summary"));
}

#[test]
fn overview_aligns_details_and_wraps_values_without_splitting_embedded_separators() {
    let mut doc = search_document();
    doc.sections[0].views[0].items[0].details = vec![
        "URL: https://example.org:9090/a: b=c".into(),
        "owner=platform".into(),
        format!("Detail: {}tail", "x".repeat(36)),
    ];
    let mut state = OverviewWorkbenchState::new(doc);
    state.focus_next();
    let screen = render(&mut state, 60, 18);
    assert!(screen.contains(&format!("{:<20}alpha", "uid")));
    assert!(screen.contains(&format!("{:<20}https://example.org:9090/a: b=c", "URL")));
    assert!(screen.contains("owner=platform"));
    assert!(screen.contains("tail"));
    assert!(!screen.contains("xtail"));
}

#[test]
fn overview_search_shows_the_prompt_then_the_matching_item() {
    let mut state = OverviewWorkbenchState::new(search_document());
    state.focus_previous();
    state.item_state.select(Some(2));
    state.start_search(SearchDirection::Backward);
    for ch in "gammx".chars() {
        state.handle_search_key(KeyCode::Char(ch));
    }
    state.handle_search_key(KeyCode::Backspace);
    let screen = render(&mut state, 60, 18);
    assert!(screen.contains("Search ?"));
    assert!(screen.contains("Enter search"));
    assert!(screen.contains("Esc cancel"));
    assert_eq!(screen.matches("gamm").count(), 1);
    assert!(!screen.contains("Esc/q exit"));
    state.handle_search_key(KeyCode::Enter);
    assert_eq!(state.focus, OverviewPane::Items);
    assert_eq!(state.item_state.selected(), Some(2));
    let screen = render(&mut state, 60, 18);
    assert!(screen.contains("Matched 'gamm'"));
    assert!(screen.contains("Items 3/3"));
}

#[test]
fn repeat_search_wraps_within_current_view_items() {
    let mut state = OverviewWorkbenchState::new(search_document());

    state.start_search(SearchDirection::Forward);
    for ch in ['b', 'l', 'o', 'c', 'k'] {
        state.handle_search_key(KeyCode::Char(ch));
    }
    state.handle_search_key(KeyCode::Enter);
    assert_eq!(state.item_state.selected(), Some(0));

    state.repeat_search();
    assert_eq!(state.item_state.selected(), Some(2));
    assert_eq!(
        state.search_status,
        "Next match for 'block' at item 3 of 3 in the current view."
    );

    state.repeat_search();
    assert_eq!(state.item_state.selected(), Some(0));
    assert_eq!(
        state.search_status,
        "Next match for 'block' at item 1 of 3 in the current view."
    );
}

#[test]
fn backward_repeat_search_wraps_within_current_view_items() {
    let mut state = OverviewWorkbenchState::new(search_document());

    state.item_state.select(Some(2));
    state.start_search(SearchDirection::Backward);
    for ch in ['b', 'l', 'o', 'c', 'k'] {
        state.handle_search_key(KeyCode::Char(ch));
    }
    state.handle_search_key(KeyCode::Enter);
    assert_eq!(state.item_state.selected(), Some(2));

    state.repeat_search();
    assert_eq!(state.item_state.selected(), Some(0));
    assert_eq!(
        state.search_status,
        "Next match for 'block' at item 1 of 3 in the current view."
    );

    state.repeat_search();
    assert_eq!(state.item_state.selected(), Some(2));
    assert_eq!(
        state.search_status,
        "Next match for 'block' at item 3 of 3 in the current view."
    );
}
