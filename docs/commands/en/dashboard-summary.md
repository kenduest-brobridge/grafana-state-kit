# dashboard summary

## Purpose
Summarize dashboards, variables, datasources and queries from Grafana or a local export.

## When to use
Use `summary` for tables and governance reports. Use [dashboard dependencies](./dashboard-dependencies.md) for Mermaid or DOT graphs. Both commands support live and local inputs.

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

## Choose the output first

- `table` / `text`: for people reading the result directly during inventory or before review
- `governance` / `governance-json`: for reuse by `policy`, `impact` or later governance steps
- `queries-json`: for query-level analysis or external tools
- `interactive`: for drilling down once you have confirmed the source is correct

## Examples
```bash
# Build a governance report from the backup.
grafana-util dashboard summary --input-dir ./dashboards/raw --output-format governance-json
```

```bash
# Inventory live Grafana through an existing repo profile.
grafana-util dashboard summary --profile prod --output-format governance
```

```bash
# Connect to live Grafana directly and explore the result interactively.
grafana-util dashboard summary --url http://localhost:3000 --basic-user admin --prompt-password --interactive
```

## What success looks like

- you can explain the live dashboard estate without exporting it first
- governance or query output is stable enough to hand to policy, impact, CI, or another operator
- the results reflect the selected live organization or local export

## Failure checks

- if the result looks smaller than the UI, check org scope, credentials, and folder permissions first
- if a downstream command cannot consume the output, confirm whether you emitted `governance-json`, `queries-json`, or a human-readable table
- if interactive mode looks right but JSON does not, compare `--output-format` and the top-level shape
- for a reproducible offline report, keep the export and use `dashboard summary --input-dir ./dashboards/raw`

## Related commands
- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard variables](./dashboard-variables.md)
- [dashboard impact](./dashboard-impact.md)
- [dashboard policy](./dashboard-policy.md)
