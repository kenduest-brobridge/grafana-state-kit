//! Alert CLI examples and safety notes.

pub(crate) const ALERT_EXPORT_SHORT_HELP: &str = "Examples:
  grafana-util alert export --profile dev --output-dir ./alerts

Use alert import with this Classic export. Grafana may withhold contact point secrets.";
pub(crate) const ALERT_IMPORT_SHORT_HELP: &str = "Examples:
  grafana-util alert import ./alerts --profile dev
  grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json
  # Review preview.json before writing.
  grafana-util alert import ./alerts --profile dev --overwrite --if-match @preview.json

Overwrites automatically save before-* beside the input or enclosing export.
For new contact points, replace withheld [REDACTED] secrets in a private copy.
After an interruption, run alert diff before retrying.";
pub(crate) const ALERT_RESTORE_SHORT_HELP: &str = "Examples:
  grafana-util alert restore ./before --profile dev
  grafana-util alert restore ./before --profile dev --json > preview.json
  # Review preview.json before writing.
  grafana-util alert restore ./before --profile dev --yes --if-match @preview.json
  # Preview missing resources only.
  grafana-util alert import ./before --profile dev --missing-only

Restore automatically saves before-* beside the input or enclosing export. It cannot recover withheld secrets.
After an interruption, run alert diff before retrying.";

pub(crate) const ALERT_EXPORT_HELP_TEXT: &str = "Examples:

  grafana-util alert export --profile dev --output-dir ./alerts

Use this Classic export with alert import. Grafana can withhold contact point secrets.
Use workspace import-resource for complete supported native rule objects. Native notifications and redacted inventory snapshots are read-only.";
pub(crate) const ALERT_IMPORT_HELP_TEXT: &str = "Examples:

  grafana-util alert import ./alerts --profile dev
  grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json
  # Review preview.json before writing.
  grafana-util alert import ./alerts --profile dev --overwrite --if-match @preview.json

  Preview recovery on the same target:
  grafana-util alert restore ./before --profile dev

  Preview missing rules without replacing existing ones:
  grafana-util alert import ./alerts/raw/rules --profile dev --missing-only

Find before-* beside the input or enclosing export. Use the backup path printed after the write. Set --backup-dir ./before to choose it yourself.
The new backup directory holds only replaced Classic resources. It cannot restore withheld secrets or remove creations.
Replace [REDACTED] in a private copy for new contact points. On update it keeps the matching target secret.
Use alert export files here. Use workspace import-resource for complete supported native rule objects.
Native notifications and redacted inventory snapshots are read-only.";
pub(crate) const ALERT_RESTORE_HELP_TEXT: &str = "Examples:

  grafana-util alert restore ./before --profile dev
  grafana-util alert restore ./before --profile dev --json > preview.json
  # Review preview.json before writing.
  grafana-util alert restore ./before --profile dev --yes --if-match @preview.json
  # Preview missing resources only.
  grafana-util alert import ./before --profile dev --missing-only

Review the preview before writing. Missing resources are skipped. Restore backs up current resources, including any supplied policy tree, in before-* beside the input or enclosing export. Grafana can withhold secrets, which the backup cannot restore.
After an interruption, run alert diff before retrying.";
pub(crate) const ALERT_DIFF_HELP_TEXT: &str = "Examples:

  grafana-util alert diff ./alerts --profile dev
  grafana-util alert diff ./alerts --profile dev --json";
pub(crate) const ALERT_PLAN_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert plan ./alerts/desired --profile dev --save-plan plan.json\n  grafana-util alert plan --desired-dir ./alerts/desired\n  grafana-util alert plan --desired-dir ./alerts/desired --prune --dashboard-uid-map ./dashboard-map.json --panel-id-map ./panel-map.json --output-format json";
pub(crate) const ALERT_APPLY_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert apply --plan-file ./alert-plan-reviewed.json --approve\n  grafana-util alert apply --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --plan-file ./alert-plan-reviewed.json --approve --output-format json\n\nSafety:\n\n  Controlled live apply currently permits only ready alert-rule update rows with narrow rule fields: condition, data, for, noDataState, or execErrState. Create, delete, contact-point, mute-timing, policy, template, and ambiguous rule-field changes fail closed.\n  All rule baselines are read again before the first write. Changed or missing baselines stop execution with zero writes.\n  A failed update stops later writes, reports completed/failed/not-attempted identities, and exits nonzero. Earlier completed updates remain applied; verify live state and rebuild the plan before retrying.";
pub(crate) const ALERT_DELETE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert delete --kind rule --identity cpu-main\n  grafana-util alert delete --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --kind policy-tree --identity default --allow-policy-reset --output-format json";
pub(crate) const ALERT_INIT_HELP_TEXT: &str =
    "Examples:\n\n  grafana-util alert init --desired-dir ./alerts/desired";
pub(crate) const ALERT_ADD_RULE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert add-rule --desired-dir ./alerts/desired --name cpu-high --folder platform-alerts --rule-group cpu --receiver pagerduty-primary --severity critical --expr 'A' --threshold 80 --above --for 5m --label team=platform --annotation summary='CPU high'\n  grafana-util alert add-rule --desired-dir ./alerts/desired --name cpu-high --folder platform-alerts --rule-group cpu --receiver pagerduty-primary --dry-run";
pub(crate) const ALERT_CLONE_RULE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert clone-rule --desired-dir ./alerts/desired --source cpu-high --name cpu-high-staging --folder staging-alerts --rule-group cpu --receiver slack-platform\n  grafana-util alert clone-rule --desired-dir ./alerts/desired --source cpu-high --name cpu-high-staging --dry-run";
pub(crate) const ALERT_ADD_CONTACT_POINT_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert add-contact-point --desired-dir ./alerts/desired --name pagerduty-primary\n  grafana-util alert add-contact-point --desired-dir ./alerts/desired --name pagerduty-primary --dry-run";
pub(crate) const ALERT_SET_ROUTE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert set-route --desired-dir ./alerts/desired --receiver pagerduty-primary --label team=platform --severity critical\n  grafana-util alert set-route --desired-dir ./alerts/desired --receiver pagerduty-primary --label team=platform --severity critical --dry-run";
pub(crate) const ALERT_PREVIEW_ROUTE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert preview-route --desired-dir ./alerts/desired --label team=platform --severity critical";
pub(crate) const ALERT_NEW_RULE_HELP_TEXT: &str =
    "Examples:\n\n  grafana-util alert new-rule --desired-dir ./alerts/desired --name cpu-main\n  grafana-util alert add-rule --desired-dir ./alerts/desired --name cpu-main --folder platform-alerts --rule-group cpu --receiver pagerduty-primary";
pub(crate) const ALERT_NEW_CONTACT_POINT_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert new-contact-point --desired-dir ./alerts/desired --name pagerduty-primary\n  grafana-util alert add-contact-point --desired-dir ./alerts/desired --name pagerduty-primary";
pub(crate) const ALERT_NEW_TEMPLATE_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert new-template --desired-dir ./alerts/desired --name sev1-notification";
pub(crate) const ALERT_LIST_RULES_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert list-rules --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --table\n  grafana-util alert list-rules --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --output-format text\n  grafana-util alert list-rules --url http://localhost:3000 --basic-user admin --basic-password admin --all-orgs --output-format yaml";
pub(crate) const ALERT_LIST_CONTACT_POINTS_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert list-contact-points --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --table\n  grafana-util alert list-contact-points --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --output-format text\n  grafana-util alert list-contact-points --url http://localhost:3000 --basic-user admin --basic-password admin --all-orgs --output-format yaml";
pub(crate) const ALERT_LIST_MUTE_TIMINGS_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert list-mute-timings --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --table\n  grafana-util alert list-mute-timings --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --output-format text\n  grafana-util alert list-mute-timings --url http://localhost:3000 --basic-user admin --basic-password admin --all-orgs --output-format yaml";
pub(crate) const ALERT_LIST_TEMPLATES_HELP_TEXT: &str = "Examples:\n\n  grafana-util alert list-templates --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --table\n  grafana-util alert list-templates --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --output-format text\n  grafana-util alert list-templates --url http://localhost:3000 --basic-user admin --basic-password admin --all-orgs --output-format yaml";
