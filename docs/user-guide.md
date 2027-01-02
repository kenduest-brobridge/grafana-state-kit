# Grafana Utilities User Guide

Start with the [English handbook](./user-guide/en/index.md) or jump to a task below.

For day-to-day work, use `dashboard`, `datasource`, `alert` or `access` with a connection profile. Use `workspace` when you want to review several resource types together.

Before importing dashboards, check `grafana-util --version` and `grafana-util dashboard import --help`. With **v0.14.0**, always pass `--dry-run` to preview. On this branch (**v0.15.0**, unreleased), `dashboard import` previews by default. `--yes` creates missing dashboards. `--overwrite` writes immediately unless you add `--dry-run`.

## Handbook chapters

- [Handbook landing page](./user-guide/en/index.md)
- [What grafana-util is for](./user-guide/en/what-is-grafana-util.md)
- [Getting started](./user-guide/en/getting-started.md)
- [Architecture & design principles](./user-guide/en/architecture.md) (read vs write, export layouts, raw/v2 negotiation)
- [Dashboard handbook](./user-guide/en/dashboard.md)
- [Datasource handbook](./user-guide/en/datasource.md)
- [Alert handbook](./user-guide/en/alert.md)
- [Access handbook](./user-guide/en/access.md)
- [Status and optional workspace batching](./user-guide/en/status-workspace.md)
- [Scenarios](./user-guide/en/scenarios.md)
- [Best practices & recipes](./user-guide/en/recipes.md)
- [Reference](./user-guide/en/reference.md)
- [Troubleshooting & glossary](./user-guide/en/troubleshooting.md)

## Common command references

- [Command reference index](./commands/en/index.md)
- [dashboard export](./commands/en/dashboard-export.md) · [dashboard import](./commands/en/dashboard-import.md) · [dashboard restore](./commands/en/dashboard-restore.md)
- [datasource import](./commands/en/datasource-import.md) · [alert import](./commands/en/alert-import.md) · [alert restore](./commands/en/alert-restore.md)

For recovery, `dashboard restore --yes` updates existing dashboards only. See [dashboard history](./commands/en/dashboard-history.md) to recover a revision stored in Grafana.
