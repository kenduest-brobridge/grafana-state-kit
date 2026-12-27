# dashboard summary

## Purpose
Summarize dashboards, variables, datasources and queries from Grafana or a local export.

## When to use
Use `summary` for tables and governance reports. Use [dashboard dependencies](./dashboard-dependencies.md) for Mermaid or DOT graphs. Both commands support live and local inputs.

```bash
# Build a governance report from the backup.
grafana-util dashboard summary --input-dir ./dashboards/raw --output-format governance-json
```

## Before / After

Before running the command, choose the organization or export directory. Afterward, use the report to identify dashboards that need a closer look.

## Key flags
- `--input-dir` selects a local export directory.
- `--page-size`: dashboard search page size.
- `--concurrency`: maximum parallel fetch workers. In a parallel single-org scan, each dashboard GET gets at most three attempts across HTTP 429 and 502–504 combined. If Grafana denies access to the current organization, the scan stops.
- `--org-id`: summarize one explicit Grafana org.
- `--all-orgs`: summarize across visible orgs.
- `--output-format`, `--output-file`, `--interactive`, `--no-header`: output controls.
- `--report-columns`: trim table, csv, or tree-table query output to the selected fields. Use `all` for the full query-column set.
- `--list-columns`: print the supported `--report-columns` values and exit.
- `--progress`: show fetch progress.

## Examples
```bash
# Summarize live Grafana dashboards through the canonical dashboard summary command.
grafana-util dashboard summary --url http://localhost:3000 --basic-user admin --basic-password admin --output-format governance
```

```bash
# Summarize live Grafana dashboards through the canonical dashboard summary command.
grafana-util dashboard summary --url http://localhost:3000 --basic-user admin --basic-password admin --interactive
```

## Related commands
- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard variables](./dashboard-variables.md)
- [dashboard policy](./dashboard-policy.md)

## What success looks like

- you can explain the live dashboard estate without exporting it first
- governance or query output is stable enough to hand to policy, impact, CI, or another operator
- the results reflect the selected live organization or local export

## Failure checks

- if the result looks smaller than the UI, check org scope, credentials, and folder permissions first
- if a downstream command cannot consume the output, confirm whether you emitted `governance-json`, `queries-json`, or a human-readable table
- for a reproducible offline report, keep the export and use `dashboard summary --input-dir ./dashboards/raw`
