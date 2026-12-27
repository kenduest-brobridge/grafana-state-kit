# dashboard diff

Pass the directory directly or use `--input-dir`. Choose one input only.

For raw dashboards without embedded folder metadata, diff uses the exported index and folder inventory to compare the source folder against Grafana. By default a revision change counts as a difference. Add `--ignore-version` to ignore only the dashboard's top-level version. Folder changes and nested fields such as panel plugin versions still count.

```bash
# Compare the backup with dev, including revisions.
grafana-util dashboard diff ./dashboards --profile dev --output-format json
# Ignore only the top-level dashboard version.
grafana-util dashboard diff ./dashboards --profile dev --ignore-version
# Check the Classic import after remapping and show only changed lines.
grafana-util dashboard diff ./dashboards/raw --profile stage --map-datasource prom-dev=prom-stage --ignore-version --context-lines 0
```

Reuse the complete single-organization export directory. If the index and files disagree, check for missing or stale files. To select a subset, inspect it first and pass the resource directory explicitly.


## Purpose
Compare local dashboard files against live Grafana dashboards.

## When to use
Use this when you want to see what would change before importing or publishing a dashboard bundle.

## Key flags
- `--input-dir`: compare this export directory against Grafana.
- `--input-format`: choose `raw` or `provisioning`.
- `--local`, `--run`, `--run-id`: compare the dashboard lane from the artifact workspace instead of passing `--input-dir`.
- `--import-folder-uid`: override the destination folder UID for the comparison.
- `--map-datasource OLD=NEW` applies the same fixed UID mapping as Classic import in memory. Repeat for multiple UIDs. Use import preview to check target datasource availability.
- `--context-lines` shows three unchanged lines on each side by default. Set it to `0` for changes only in text and JSON `diffText`.
- `--output-format`: choose `text` or `json`.

## Examples
```bash
# Compare local dashboard files against live Grafana dashboards.
grafana-util dashboard diff --url http://localhost:3000 --basic-user admin --basic-password admin --input-dir ./dashboards/raw
```

```bash
# Compare local dashboard files against live Grafana dashboards.
grafana-util dashboard diff ./dashboards/raw --profile dev --output-format json
```

```bash
# Compare the latest profile artifact workspace dashboard run against live Grafana.
grafana-util dashboard diff --profile prod --local --output-format json
```

## Related commands
- [dashboard export](./dashboard-export.md)
- [dashboard import](./dashboard-import.md)
- [dashboard dependencies](./dashboard-dependencies.md)
- [Shared diff JSON contract](../../user-guide/en/diff-json-contract.md)

CLI schema lookup:

- `grafana-util dashboard diff --help-schema`
- [shared diff JSON contract](../../user-guide/en/diff-json-contract.md)
