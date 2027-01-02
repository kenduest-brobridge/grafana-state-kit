# grafana-state-kit

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/release/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)

English | [繁體中文](./README.zh-TW.md)

**Move Grafana dashboards between environments without editing every panel.**

**`grafana-util`** is a Rust CLI for backing up, moving and restoring dashboards on Grafana **12.0+**. If staging and production use different Prometheus datasources, map the references once and preview what would change in production. On this branch, dashboard import automatically backs up existing dashboards before overwriting them.

Use it on a single dashboard or back up dashboards across organizations. For a review-first batch, use [workspace preview](docs/commands/en/workspace-preview.md) to save a plan, inspect it, then run [workspace apply](docs/commands/en/workspace-apply.md).

[Install](#install) · [First backup](#back-up-and-compare-dashboards) · [Release differences](#release-differences) · [Handbook](docs/user-guide/en/index.md)

## Before / After

| Task | Working one item at a time | With grafana-state-kit |
| --- | --- | --- |
| Back up dashboards | Export individual dashboards and keep track of their folders. | [Export by organization](docs/commands/en/dashboard-export.md) with folder information and optional revision history. Empty organizations appear in the inventory too. |
| Move staging dashboards to production | Look up datasource references and edit dashboard JSON. | [Map the source datasource to the destination](docs/commands/en/dashboard-import.md) across the selected dashboards. Keep dashboard UIDs, query text and the original files intact. |
| Share a dashboard with another team | Decide which environment-specific settings to remove. | [Export a shareable file](docs/commands/en/dashboard-export.md) in Classic or supported v2 format. Let the recipient choose datasources during Grafana import. |
| Retire a datasource | Search panels and variables for references. | [Trace dependencies](docs/commands/en/dashboard-dependencies.md) across live dashboards or a local backup and export a diagram. |
| Investigate an unexpected change | Compare JSON files and look for an older copy. | [Compare the backup with Grafana](docs/commands/en/dashboard-diff.md), inspect [revision history](docs/commands/en/dashboard-history.md) and restore the affected dashboard. |

## What happens when you overwrite?

The following features describe **main**. [Check your installed release](#release-differences) before writing.

1. **Preview the destination.** See which dashboards would be created, updated or skipped. Pick individual dashboards in the terminal.
2. **Protect edits made after preview.** With the optional `--if-match` check, a change to the reviewed input or target stops the import.
3. **Recover selectively.** The CLI backs up existing dashboards before replacing them. [Restore](docs/commands/en/dashboard-restore.md) updates matching UIDs only. Use a separate missing-only import to recreate deleted dashboards.

## Beyond dashboards

| Area | What you can do |
| --- | --- |
| [Terminal browser](docs/commands/en/dashboard-browse.md) | Search the live folder tree, open revision history or inspect a local backup offline. |
| [Datasources](docs/commands/en/datasource-import.md) | Compare settings across organizations and identify which credentials you need to supply. Grafana does not return stored secret values. |
| [Alerting](docs/user-guide/en/alert.md) | Move rules and contact points, preview notification routing and remap dashboard links. |
| [Access](docs/commands/en/access.md) | Compare users, teams and service accounts. Review membership removals before applying them. |
| [Automation](docs/commands/en/dashboard-summary.md) | Generate JSON reports of queries, variables and datasource usage for CI or an inventory review. |

## Install

On Linux x86-64 or Apple silicon Macs, install the latest [GitHub release](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest).

```bash
# Download and run the installer.
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh -o install-grafana-util.sh &&
  sh install-grafana-util.sh
```

The installer uses `/usr/local/bin` when writable, otherwise `$HOME/.local/bin`. Follow any PATH instructions it prints, then run `grafana-util --version`. See [installation options](docs/user-guide/en/getting-started.md) for RPM, pinned versions and shell completion.

## Back up and compare dashboards

Replace the example URL and set `GRAFANA_API_TOKEN` in your shell. The profile saves the variable name. Use a fresh directory for each backup and protect the exported files.

```bash
# Save this connection once.
grafana-util config profile add dev --url https://grafana.example.com --token-env GRAFANA_API_TOKEN
# Check server health.
grafana-util config profile validate --profile dev --live
# Export dashboards visible to this account.
grafana-util dashboard export --profile dev --output-dir ./dashboards
# Compare the Classic backup with Grafana.
grafana-util dashboard diff --input-dir ./dashboards/raw --profile dev
# Preview an import without writing to Grafana.
grafana-util dashboard import --input-dir ./dashboards/raw --profile dev --dry-run
```

## Release differences

**Check `grafana-util dashboard import --help` before writing.** The installer follows published releases. The commands below describe this checkout, planned for v0.15.0 and not yet released. See the [changelog](CHANGELOG.md) for migration notes.

| Task | v0.14.0 | This branch |
| --- | --- | --- |
| Preview import | Always pass `--dry-run` | Preview by default |
| Create new dashboards | Omit `--dry-run` | Add `--yes` after the preview |
| Preview updates | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| Recover existing dashboards | Preview an import from the backup | Preview with `grafana-util dashboard restore ./before --profile dev` |

On this branch, **`dashboard import --overwrite` writes immediately**. Check the destination first. To restore from a pre-overwrite backup, replace `./before` with its actual path and add `--yes` after reviewing the preview. Restore skips missing dashboards. Use [import with `--missing-only`](docs/commands/en/dashboard-import.md) to recreate them.

## Documentation

- [Dashboard backup and migration](docs/user-guide/en/dashboard.md) · [Staging to production](docs/user-guide/en/recipes.md#recipe-1-moving-dashboards-between-environments) · [Restore](docs/commands/en/dashboard-restore.md) · [Troubleshooting](docs/user-guide/en/troubleshooting.md)
- [Datasources](docs/commands/en/datasource.md) · [Alerts](docs/commands/en/alert-import.md) · [Access](docs/commands/en/access.md) · [Profiles](docs/commands/en/profile.md)
- [Handbook](docs/user-guide/en/index.md) · [Command reference](docs/commands/en/index.md) · [Published docs](https://kenduest-brobridge.github.io/grafana-state-kit/) · [Development](docs/DEVELOPER.md)
