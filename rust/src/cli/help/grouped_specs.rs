use super::grouped::{GroupedHelpRow, GroupedHelpSection, GroupedHelpSpec};

const ALERT_RECOVERY_PREVIEW: &str = "  grafana-util alert restore ./before --profile dev";

macro_rules! row {
    ($name:literal, $summary:literal) => {
        GroupedHelpRow {
            name: $name,
            summary: $summary,
        }
    };
}

macro_rules! section {
    ($heading:literal, [$($row:expr),+ $(,)?]) => {
        GroupedHelpSection {
            heading: $heading,
            rows: &[$($row),+],
        }
    };
}

const HELP: GroupedHelpRow = row!("-h, --help", "Print help.");
const CONFIG: GroupedHelpRow = row!(
    "--config <FILE>",
    "Override the profile and artifact configuration file."
);
const COLOR: GroupedHelpRow = row!("--color <COLOR>", "Output color: auto, always, or never.");
const GROUP_OPTIONS: GroupedHelpSection = section!("Options", [HELP, CONFIG]);
const COLOR_GROUP_OPTIONS: GroupedHelpSection = section!("Options", [HELP, CONFIG, COLOR]);

pub(crate) struct GroupedHelpEntrypoint {
    pub(crate) path: &'static [&'static str],
    pub(crate) aliases: &'static [&'static [&'static str]],
    pub(crate) spec: &'static GroupedHelpSpec,
}

pub(crate) const UNIFIED_ROOT_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Start Here",
            [
                row!("version", "Confirm the binary and version."),
                row!("completion", "Generate Bash or Zsh shell completion."),
                row!("status", "Run read-only live or staged checks."),
                row!("config", "Save and inspect connection profiles."),
            ]
        ),
        section!(
            "Manage Resources",
            [
                row!(
                    "export",
                    "Back up dashboards, alerts, datasources, or access inventory."
                ),
                row!(
                    "dashboard",
                    "Browse, export, import, compare and edit dashboards."
                ),
                row!(
                    "datasource",
                    "Browse, list, change, export, import, and diff datasources."
                ),
                row!("alert", "List rules, compare exports or restore backups."),
                row!(
                    "access",
                    "Manage users, orgs, teams, service accounts, and tokens."
                ),
            ]
        ),
        section!(
            "Batch Changes",
            [row!(
                "workspace",
                "Preview a batch or write a saved plan with apply --live. CI is optional."
            )]
        ),
        section!("Options", [HELP, row!("-V, --version", "Print version."), CONFIG, COLOR]),
    ],
    footer: &[
        "Suggested flow:",
        "  grafana-util --version",
        "  grafana-util status live --url http://localhost:3000 --basic-user admin --prompt-password --output-format yaml",
        "  grafana-util config profile add dev --url http://localhost:3000 --token-env GRAFANA_API_TOKEN",
        "  grafana-util dashboard list --profile dev",
        "  grafana-util alert list --profile dev",
        "",
        "Preview alert recovery from a backup:",
        ALERT_RECOVERY_PREVIEW,
        "",
        "More help:",
        "  grafana-util <COMMAND> --help",
        "  grafana-util --help-full",
        "  grafana-util --help-flat",
    ],
};

pub(crate) const DASHBOARD_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util dashboard [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Browse & Inspect",
            [
                row!("browse", "Browse dashboards interactively."),
                row!("list", "List dashboard summaries."),
                row!("get", "Fetch one dashboard JSON draft."),
                row!("variables", "List dashboard variables."),
                row!(
                    "history",
                    "Inspect revisions or restore one with history restore."
                ),
            ]
        ),
        section!(
            "Export & Import",
            [
                row!(
                    "export",
                    "Back up dashboards or share one JSON file with --dashboard-uid."
                ),
                row!(
                    "import",
                    "Preview from PATH. Write with --yes or --overwrite."
                ),
                row!(
                    "restore",
                    "Preview a backup. Add --yes to update existing dashboards only."
                ),
                row!("convert", "Convert or repair local dashboard artifacts."),
            ]
        ),
        section!(
            "Review & Diff",
            [
                row!(
                    "diff",
                    "Compare Classic or native v2 dashboards against Grafana."
                ),
                row!(
                    "plan",
                    "List proposed actions and remote-only dashboards without writing."
                ),
                row!("review", "Check one local dashboard JSON draft."),
                row!("summary", "Summarize live or exported dashboards."),
                row!(
                    "dependencies",
                    "Show dashboard, datasource, variable, and alert dependencies."
                ),
                row!("impact", "Show datasource blast radius."),
            ]
        ),
        section!(
            "Edit & Publish",
            [
                row!("clone", "Clone one dashboard into a local draft."),
                row!(
                    "clone-folder",
                    "Copy dashboards between live folders. Preview with --dry-run."
                ),
                row!("patch", "Modify one local dashboard JSON draft."),
                row!("serve", "Preview local dashboard drafts."),
                row!(
                    "edit-live",
                    "Edit one live dashboard through a local editor."
                ),
                row!("publish", "Publish one local dashboard JSON draft."),
                row!("delete", "Delete live dashboards after explicit selection."),
            ]
        ),
        section!(
            "Advanced",
            [row!(
                "policy",
                "Check dashboard summary JSON against a policy."
            )]
        ),
        GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util dashboard <COMMAND> --help",
        "  grafana-util dashboard import --help-full",
        "  grafana-util dashboard summary --help-full",
    ],
};

pub(crate) const STATUS_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util status [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Live Read-Only",
            [
                row!("live", "Check live Grafana state."),
                row!(
                    "capabilities",
                    "Check dashboard API read support in a namespace."
                ),
                row!(
                    "overview",
                    "Open a live or staged overview; use `overview live` first."
                ),
                row!(
                    "resource",
                    "List or get resources. Summary files cannot be restored."
                ),
                row!("snapshot", "Export or review live dashboard snapshots."),
            ]
        ),
        section!(
            "Staged Review",
            [
                row!("staged", "Check local staged files before apply workflows."),
                row!(
                    "overview",
                    "Summarize local files with `overview --dashboard-export-dir DIR`."
                ),
            ]
        ),
        GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util status <COMMAND> --help",
        "  grafana-util status --help-schema",
    ],
};

pub(crate) const EXPORT_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util export [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Export by Resource",
            [
                row!(
                    "dashboard",
                    "Use raw/ for restore. Use prompt/ or share/ for Grafana import."
                ),
                row!(
                    "alert",
                    "Reuse the export directory for diff and import. Check contact point secrets."
                ),
                row!(
                    "datasource",
                    "Export inventory or provisioning files. Supply missing secrets separately."
                ),
                row!(
                    "access",
                    "Inventory users, orgs, teams or service accounts. No token values."
                ),
            ]
        ),
        GROUP_OPTIONS,
    ],
    footer: &[
        "Read-only inventories:",
        "  status resource summary files cannot be restored.",
        "",
        "More help:",
        "  grafana-util export <COMMAND> --help",
    ],
};

pub(crate) const DATASOURCE_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util datasource [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Browse & Inspect",
            [
                row!("browse", "Browse live datasources interactively."),
                row!(
                    "list",
                    "List datasource inventory from live Grafana or local exports."
                ),
                row!("types", "Show supported datasource type templates."),
            ]
        ),
        section!(
            "Change Live",
            [
                row!("add", "Create one datasource."),
                row!("modify", "Modify one datasource."),
                row!("delete", "Delete one datasource."),
            ]
        ),
        section!(
            "Export & Import",
            [
                row!("export", "Back up datasource inventory."),
                row!(
                    "import",
                    "Preview from PATH. Write with --yes or --overwrite."
                ),
                row!("diff", "Compare local datasource exports against Grafana."),
                row!("plan", "Preview datasource changes against live Grafana."),
            ]
        ),
        COLOR_GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util datasource <COMMAND> --help",
        "  grafana-util datasource --help-full",
    ],
};

pub(crate) const ACCESS_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util access [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Inventory",
            [
                row!("browse", "Browse users, teams, orgs and service accounts."),
                row!("plan", "Preview changes from access exports."),
            ]
        ),
        section!(
            "People & Teams",
            [
                row!(
                    "user",
                    "List, add, modify, export, import, diff, or delete users."
                ),
                row!(
                    "team",
                    "Browse, list, add, modify, export, import, diff, or delete teams."
                ),
            ]
        ),
        section!(
            "Orgs & Automation",
            [
                row!(
                    "org",
                    "List, add, modify, export, import, diff, or delete orgs."
                ),
                row!("service-account", "Manage service accounts and tokens."),
            ]
        ),
        GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util access <COMMAND> --help",
        "  grafana-util access --help-full",
    ],
};

pub(crate) const WORKSPACE_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util workspace [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Beginner Path",
            [
                row!("scan", "Inspect discovered or explicit staged inputs."),
                row!(
                    "test",
                    "Check whether the staged workspace is structurally safe."
                ),
                row!(
                    "preview",
                    "Inspect changes and save a plan with --save-plan FILE."
                ),
                row!("apply", "Write the saved plan to Grafana with --live FILE."),
                row!(
                    "import-resource",
                    "Preview one variable or rule. Add --yes to write."
                ),
            ]
        ),
        section!(
            "Advanced",
            [
                row!(
                    "package",
                    "Package exported resources into one local workspace bundle."
                ),
                row!(
                    "ci",
                    "Check packages, mark reviews or audit changes in automation."
                ),
            ]
        ),
        GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util workspace <COMMAND> --help",
        "  grafana-util workspace ci --help",
        "  grafana-util dashboard policy --help",
        "  grafana-util workspace --help-full",
        "  grafana-util workspace --help-schema",
    ],
};

pub(crate) const ALERT_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util alert [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Inventory",
            [
                row!("list-rules", "List live alert rules. Shortcut: alert list."),
                row!("list-contact-points", "List live contact points."),
                row!("list-mute-timings", "List live mute timings."),
                row!("list-templates", "List live notification templates."),
                row!("delete", "Delete one explicit live alert resource."),
            ]
        ),
        section!(
            "Backup & Compare",
            [
                row!("export", "Export alerting resources."),
                row!(
                    "import",
                    "Preview from PATH. Write with --yes or --overwrite."
                ),
                row!("restore", "Restore existing alert resources from a backup."),
                row!("diff", "Compare local alert files against Grafana."),
            ]
        ),
        section!(
            "Edit Local Files",
            [
                row!("init", "Initialize a staged desired-state tree."),
                row!("add-rule", "Author a managed alert rule."),
                row!("clone-rule", "Clone a staged alert rule."),
                row!("add-contact-point", "Author a managed contact point."),
                row!("set-route", "Set the managed notification route."),
                row!("preview-route", "Preview managed route matching."),
                row!("new-rule", "Seed a low-level rule scaffold."),
                row!(
                    "new-contact-point",
                    "Seed a low-level contact point scaffold."
                ),
                row!("new-template", "Seed a low-level template scaffold."),
            ]
        ),
        section!(
            "Review & Apply",
            [
                row!(
                    "plan",
                    "Preview changes from PATH. Use --save-plan FILE to keep the plan."
                ),
                row!(
                    "apply",
                    "Write supported rule updates with --plan-file FILE --approve."
                ),
            ]
        ),
        COLOR_GROUP_OPTIONS,
    ],
    footer: &[
        "Preview recovery on the original target:",
        ALERT_RECOVERY_PREVIEW,
        "",
        "More help:",
        "  grafana-util alert <COMMAND> --help",
        "  grafana-util alert --help-full",
    ],
};

pub(crate) const CONFIG_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util config [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Connection Setup",
            [row!(
                "profile",
                "Add, list, show, validate, and initialize Grafana connection profiles."
            )]
        ),
        GROUP_OPTIONS,
    ],
    footer: &["More help:", "  grafana-util config profile --help"],
};

pub(crate) const PROFILE_HELP_SPEC: GroupedHelpSpec = GroupedHelpSpec {
    usage: "grafana-util config profile [OPTIONS] <COMMAND>",
    sections: &[
        section!(
            "Daily Use",
            [
                row!("add", "Save one Grafana connection profile."),
                row!("list", "List configured profile names."),
                row!("current", "Show which profile would be selected."),
                row!("show", "Inspect one profile."),
                row!(
                    "validate",
                    "Validate config and optionally check live reachability."
                ),
            ]
        ),
        section!(
            "Setup & Examples",
            [
                row!("init", "Create a starting grafana-util.yaml."),
                row!("example", "Render an annotated config example."),
            ]
        ),
        COLOR_GROUP_OPTIONS,
    ],
    footer: &[
        "More help:",
        "  grafana-util config profile <COMMAND> --help",
    ],
};

pub(crate) const GROUPED_HELP_ENTRYPOINTS: &[GroupedHelpEntrypoint] = &[
    GroupedHelpEntrypoint {
        path: &[],
        aliases: &[],
        spec: &UNIFIED_ROOT_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["status"],
        aliases: &[],
        spec: &STATUS_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["export"],
        aliases: &[],
        spec: &EXPORT_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["dashboard"],
        aliases: &[&["db"]],
        spec: &DASHBOARD_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["datasource"],
        aliases: &[&["ds"]],
        spec: &DATASOURCE_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["access"],
        aliases: &[],
        spec: &ACCESS_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["workspace"],
        aliases: &[],
        spec: &WORKSPACE_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["alert"],
        aliases: &[],
        spec: &ALERT_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["config"],
        aliases: &[],
        spec: &CONFIG_HELP_SPEC,
    },
    GroupedHelpEntrypoint {
        path: &["config", "profile"],
        aliases: &[],
        spec: &PROFILE_HELP_SPEC,
    },
];

pub(crate) fn find_grouped_help_entrypoint(
    path: &[String],
) -> Option<&'static GroupedHelpEntrypoint> {
    GROUPED_HELP_ENTRYPOINTS.iter().find(|entrypoint| {
        entrypoint.path == path || entrypoint.aliases.iter().any(|alias| *alias == path)
    })
}
