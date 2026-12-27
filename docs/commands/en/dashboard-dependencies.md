# dashboard dependencies

## Purpose
Inspect relationships between dashboards, variables, datasources and alerts from Grafana or a local export.

## When to use
Use this command for dependency graphs. For tables, query inventories or governance reports, use [dashboard summary](./dashboard-summary.md).

## Before / After

Start with a dashboard tree or saved reports. The resulting graph shows which dashboards depend on each datasource.

## Key flags
- Use `--profile` or `--url` for live data, or `--input-dir` for local files.
- `--input-format` accepts `raw`, `provisioning` or `git-sync`. Select `--input-type raw` or `--input-type source` for mixed roots.
- Pass the `governance-json` and `queries-json` reports from `dashboard summary` to `--governance` and `--queries`, respectively. Add alert relationships with `--alert-contract`.
- `--output-format` accepts `text`, `json`, `mermaid` or `dot`.
- Write to `--output-file` and optionally include `--also-stdout`. Use `--interactive` for a terminal view.

## Examples
```bash
# Draw live dependencies in Mermaid format.
grafana-util dashboard dependencies --profile dev --output-format mermaid
# Inspect dependencies offline.
grafana-util dashboard dependencies --input-dir ./dashboards/raw --output-format text
# Read provisioned dashboards and emit JSON.
grafana-util dashboard dependencies --input-dir ./dashboards/provisioning --input-format provisioning --output-format json
```

## Related commands
- [dashboard export](./dashboard-export.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard policy](./dashboard-policy.md)
