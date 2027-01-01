# grafana-state-kit
### Manage Grafana dashboards, datasources, alerts and access from the terminal

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/release/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)

English | [繁體中文](./README.zh-TW.md)

**Back up Grafana dashboards, compare changes and recover earlier versions with `grafana-util`.** The Rust CLI also manages datasources, alerts and access on Grafana **12.0+**.

For optional review-first batch operations, use [workspace preview](docs/commands/en/workspace-preview.md) and [workspace apply](docs/commands/en/workspace-apply.md).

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

## Before / After

**Check `grafana-util dashboard import --help` before writing.** The installer follows published releases. The commands below describe this checkout.

| Task | v0.14.0 | This branch |
| --- | --- | --- |
| Preview import | Always pass `--dry-run` | Preview by default |
| Preview updates | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| Recover existing dashboards | Preview an import from the backup | Preview with `grafana-util dashboard restore ./before --profile dev` |

On this branch, **`dashboard import --overwrite` writes immediately**. Check the destination first. To restore from a pre-overwrite backup, replace `./before` with its actual path and add `--yes` after reviewing the preview. Restore skips missing dashboards. Use [import with `--missing-only`](docs/commands/en/dashboard-import.md) to recreate them.

## Documentation

- [Dashboard backup and migration](docs/user-guide/en/dashboard.md) · [Restore](docs/commands/en/dashboard-restore.md) · [Troubleshooting](docs/user-guide/en/troubleshooting.md)
- [Datasources](docs/commands/en/datasource.md) · [Alerts](docs/commands/en/alert-import.md) · [Access](docs/commands/en/access.md) · [Profiles](docs/commands/en/profile.md)
- [Handbook](docs/user-guide/en/index.md) · [Command reference](docs/commands/en/index.md) · [Published docs](https://kenduest-brobridge.github.io/grafana-state-kit/) · [Development](docs/DEVELOPER.md)
