//! Text output shared by status and workspace commands.

use super::discovery_model::render_discovery_summary_from_value;
use super::{
    render_domain_finding_summary, render_project_status_decision_order,
    render_project_status_signal_summary, ProjectStatus,
};
use serde_json::Value;

pub(crate) fn render_project_status_text(status: &ProjectStatus) -> Vec<String> {
    let mut lines = vec![
        "Project status".to_string(),
        format!(
            "Overall: status={} scope={} domains={} present={} blocked={} blockers={} warnings={} freshness={}",
            status.overall.status,
            status.scope,
            status.overall.domain_count,
            status.overall.present_count,
            status.overall.blocked_count,
            status.overall.blocker_count,
            status.overall.warning_count,
            status.overall.freshness.status,
        ),
    ];
    if let Some(discovery) = status.discovery.as_ref().and_then(Value::as_object) {
        if let Some(summary) = render_discovery_summary_from_value(discovery) {
            lines.push(summary);
        }
    }
    if let Some(summary) = render_project_status_signal_summary(status) {
        lines.push(summary);
    }
    if let Some(order) = render_project_status_decision_order(status) {
        lines.push("Decision order:".to_string());
        lines.extend(order);
    }
    if !status.domains.is_empty() {
        lines.push("Domains:".to_string());
        for domain in &status.domains {
            let mut line = format!(
                "- {} status={} mode={} primary={} blockers={} warnings={} freshness={}",
                domain.id,
                domain.status,
                domain.mode,
                domain.primary_count,
                domain.blocker_count,
                domain.warning_count,
                domain.freshness.status,
            );
            if let Some(action) = domain.next_actions.first() {
                line.push_str(&format!(" next={action}"));
            }
            if let Some(summary) = render_domain_finding_summary(&domain.blockers) {
                line.push_str(&format!(" blockerKinds={summary}"));
            }
            if let Some(summary) = render_domain_finding_summary(&domain.warnings) {
                line.push_str(&format!(" warningKinds={summary}"));
            }
            lines.push(line);
        }
    }
    if !status.top_blockers.is_empty() {
        lines.push("Top blockers:".to_string());
        for blocker in status.top_blockers.iter().take(5) {
            lines.push(format!(
                "- {} {} count={} source={}",
                blocker.domain, blocker.kind, blocker.count, blocker.source
            ));
        }
    }
    if !status.next_actions.is_empty() {
        lines.push("Next actions:".to_string());
        for action in status.next_actions.iter().take(5) {
            lines.push(format!(
                "- {} reason={} action={}",
                action.domain, action.reason_code, action.action
            ));
        }
    }
    lines
}
