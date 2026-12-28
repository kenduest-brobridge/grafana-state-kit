# dashboard diff

Exit status `0` means the dashboards match. Status `1` means the comparison completed and found changed or missing dashboards. Both return a report on stdout. Status `2` means the comparison failed, for example because of invalid input or authentication. Read stderr for the error and discard any partial output.

Check `selected=` on stderr for the format used. With a mixed export, `--input-format auto` prefers a supported v2 API and can use the independent Classic copy on a collection 404. Authentication failures and server errors stop the comparison.

Pass one JSON file or directory directly or use `--input-dir`. A single file is detected automatically and neighboring files are ignored. Directories keep the Classic `raw` default. For mixed backups, use `--input-format auto` on both commands against the same target and namespace. If importing with Classic options such as `--ensure-folders`, use `--input-format raw` on both.

For raw dashboards without embedded folder metadata, diff uses the exported index and folder inventory to compare the source folder against Grafana. By default a revision change counts as a difference. Add `--ignore-version` to ignore only the dashboard's top-level version. Folder changes and nested fields such as panel plugin versions still count.

```bash
# Compare the backup with dev, including revisions.
grafana-util dashboard diff ./dashboards --profile dev --output-format json
# Compare just one dashboard.
grafana-util dashboard diff ./one/share/cpu.classic.json --profile dev
# Compare an automatically selected format with a mapped datasource.
grafana-util dashboard diff ./native --profile stage --input-format auto --map-datasource prom-dev=prom-stage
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
- `--input-dir` accepts a file or export directory.
- `--input-format` accepts `auto`, `raw`, `provisioning` or `resource-v2`.
- To require native v2, use `grafana-util dashboard diff ./native --profile dev --input-format resource-v2`. Set `--resource-namespace` to select the target namespace. A missing collection stops explicit v2 comparison. A missing dashboard counts as a difference. Differences return a nonzero exit code with the report on stdout.
- `--local`, `--run`, `--run-id`: compare the dashboard lane from the artifact workspace instead of passing `--input-dir`.
- `--import-folder-uid`: override the destination folder UID for the comparison.
- `--map-datasource OLD=NEW` applies the same fixed UID mapping as Classic or v2 import in memory. Repeat for multiple UIDs. Use import preview to check target datasource availability.
- `--context-lines` shows three unchanged lines on each side by default. Set it to `0` for changes only in text and JSON `diffText`.
- `--output-format`: choose `text` or `json`.

## Examples
```bash
# Compare local dashboard files against live Grafana dashboards.
grafana-util dashboard diff --url http://localhost:3000 --basic-user admin --prompt-password --input-dir ./dashboards/raw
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
