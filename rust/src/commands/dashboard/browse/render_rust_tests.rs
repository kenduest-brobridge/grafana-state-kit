#![cfg(test)]
use super::super::browse_state::SearchState;
use super::*;
use crate::dashboard::delete_support::DeletePlan;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn empty_document() -> super::super::browse_support::DashboardBrowseDocument {
    super::super::browse_support::DashboardBrowseDocument {
        summary: super::super::browse_support::DashboardBrowseSummary {
            root_path: None,
            dashboard_count: 0,
            folder_count: 0,
            org_count: 1,
            scope_label: "current-org".to_string(),
        },
        nodes: Vec::new(),
    }
}

fn dashboard_node(uid: &str, title: &str) -> super::super::browse_support::DashboardBrowseNode {
    super::super::browse_support::DashboardBrowseNode {
        kind: super::super::browse_support::DashboardBrowseNodeKind::Dashboard,
        title: title.to_string(),
        path: "Platform".to_string(),
        uid: Some(uid.to_string()),
        depth: 1,
        meta: format!("uid={uid}"),
        details: vec![
            "Type: Dashboard".into(),
            format!("Title: {title}"),
            format!("UID: {uid}"),
            "Local browse: live details are unavailable.".into(),
            "Source file: dashboards/cpu-main.json".into(),
            "Local browse: delete actions are unavailable.".into(),
        ],
        url: None,
        org_name: "Acme".to_string(),
        org_id: "42".to_string(),
        child_count: 0,
    }
}

fn screen(state: &mut BrowserState, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| render_dashboard_browser_frame(frame, state))
        .unwrap();
    format!("{}", terminal.backend())
}

#[test]
fn local_tree_and_facts_fit_read_only_terminals() {
    for (width, height) in [(60, 18), (80, 24), (100, 28)] {
        let mut document = empty_document();
        document.summary.dashboard_count = 1;
        let title = format!("CPU {} tail", "A".repeat(90));
        document.nodes.push(dashboard_node("cpu-main", &title));
        let mut state = BrowserState::new_with_mode(document, true);

        let tree = screen(&mut state, width, height);
        assert_eq!(tree.matches("Tree").count(), 1, "{tree}");
        assert!(tree.contains("CPU ") && tree.contains('…'), "{tree}");
        assert!(!tree.contains("[ ]"));
        assert_eq!(tree.contains("cpu-main.json"), width >= 90);
        state.focus_next_pane();
        let facts = screen(&mut state, width, height);
        assert!(facts.contains("Facts · dashboard"));
        assert!(facts.contains("tail"), "{facts}");
        assert!(facts.contains("cpu-main.json"));
        assert_eq!(facts.matches("UID").count(), 1, "{facts}");
        assert_eq!(facts.contains("Tree"), width >= 90);
        assert_eq!(state.detail_line_count(), 3);
        for view in [tree, facts] {
            assert_eq!(view.matches("READ-ONLY").count(), 1);
            assert!(
                view.contains("Tab") && view.contains("Esc/q exit"),
                "{view}"
            );
            for hidden in ["delete", "edit", "history", "unavailable", "uid=", "META"] {
                assert!(!view.contains(hidden), "{view}");
            }
        }
    }
}

#[test]
fn live_tree_keeps_selection_and_search_context_and_prefers_live_facts() {
    let mut document = empty_document();
    document.nodes = vec![
        dashboard_node("cpu-main", "CPU Main"),
        dashboard_node("memory", "Memory"),
    ];
    document.summary.dashboard_count = 2;
    let mut state = BrowserState::new(document);
    state.toggle_selected_node();
    state.last_search = Some(SearchState {
        direction: SearchDirection::Forward,
        query: "cpu".to_string(),
    });
    state.live_view_cache.insert(
        "42::cpu-main".into(),
        vec![
            "Live details:".into(),
            "Title: Live CPU".into(),
            "UID: cpu-main".into(),
        ],
    );
    let view = screen(&mut state, 100, 28);
    for expected in [
        "[x]",
        "[ ]",
        "1/2",
        "Selected 1",
        "/cpu",
        "Live CPU",
        "E raw JSON",
        "d delete",
    ] {
        assert!(view.contains(expected), "{view}");
    }
    assert!(!view.contains("READ-ONLY"));
    assert!(!view.contains("Source file"));
    state.start_search(SearchDirection::Backward);
    let prompt = screen(&mut state, 60, 18);
    for expected in ["Search ?", "Enter search", "Esc cancel", "n repeat"] {
        assert!(prompt.contains(expected), "{prompt}");
    }
}

#[test]
fn folder_hints_follow_batch_delete_scope() {
    let mut document = empty_document();
    let mut folder = dashboard_node("platform", "Platform");
    folder.kind = super::super::browse_support::DashboardBrowseNodeKind::Folder;
    folder.details = vec!["Title: Platform".into(), "Delete: press d".into()];
    document.nodes = vec![dashboard_node("cpu-main", "CPU Main"), folder];
    let mut state = BrowserState::new(document);
    state.select_last();
    let single = screen(&mut state, 100, 28);
    assert!(single.contains("D delete subtree including folders"));
    assert!(!single.contains("press d"));
    state.select_first();
    state.toggle_selected_node();
    state.select_last();
    let batch = screen(&mut state, 100, 28);
    assert!(batch.contains("d delete selected dashboards"));
    assert!(!batch.contains("delete subtree"));
}

#[test]
fn delete_review_keeps_batch_counts_and_last_target_visible() {
    use crate::dashboard::delete_support::DashboardDeleteTarget;
    let mut state = BrowserState::new(empty_document());
    state.pending_delete = Some(super::super::browse_state::DeleteReview::single(
        DeletePlan {
            selector_uid: None,
            selector_path: None,
            delete_folders: false,
            dashboards: (1..=25)
                .map(|i| DashboardDeleteTarget {
                    uid: format!("uid-{i}"),
                    title: "Latency".into(),
                    folder_path: "Operations".into(),
                })
                .collect(),
            folders: Vec::new(),
        },
        None,
        vec![],
    ));
    let first = screen(&mut state, 60, 18);
    assert!(first.contains("25 dashboards"), "{first}");
    assert!(first.contains("uid-1") && first.contains("scroll"));
    state.move_detail_scroll(24);
    let end = screen(&mut state, 60, 18);
    assert!(
        end.contains("uid-25") && end.contains("25 dashboards"),
        "{end}"
    );
}

#[test]
fn delete_review_distinguishes_cancel_from_exit() {
    let mut state = BrowserState::new(empty_document());
    state.pending_delete = Some(super::super::browse_state::DeleteReview::single(
        DeletePlan {
            selector_uid: None,
            selector_path: None,
            delete_folders: false,
            dashboards: Vec::new(),
            folders: Vec::new(),
        },
        None,
        Vec::new(),
    ));
    let view = screen(&mut state, 60, 18);
    for expected in [
        "Confirm delete",
        "n/Esc cancel",
        "confirm delete",
        "q",
        "exit",
    ] {
        assert!(view.contains(expected), "{view}");
    }
    assert!(!view.contains("Tab"));
}

#[test]
fn raw_edit_footer_switches_apply_to_save_while_naming_a_draft() {
    let mut state = BrowserState::new(empty_document());
    state.pending_external_edit = Some(
        super::super::browse_external_edit_dialog::ExternalEditDialogState::new(
            "cpu".into(),
            "CPU".into(),
            serde_json::Value::Null,
            Vec::new(),
        ),
    );
    let review = controls(&state);
    assert!(review.contains(&("a/Enter", "apply live")));
    assert!(review.contains(&("w", "draft filename")));
    assert!(review.contains(&("Esc/q", "discard")));
    assert!(review.contains(&("p", "refresh preview")));
    state
        .pending_external_edit
        .as_mut()
        .unwrap()
        .editing_save_path = true;
    assert_eq!(
        controls(&state),
        &[("Esc", "cancel"), ("Enter", "save draft")]
    );
}
