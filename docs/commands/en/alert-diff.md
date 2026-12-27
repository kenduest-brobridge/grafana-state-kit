# `grafana-util alert diff`

With `--output-format json`, stdout contains a single JSON document even when all items match.

Pass the directory directly or use `--diff-dir`. Choose one input only.

```bash
# Compare exported alerts with dev.
grafana-util alert diff ./alerts --profile dev --output-format json
```

Reuse the complete single-organization export directory. If the index and files disagree, check for missing or stale files. To select a subset, inspect it first and pass the resource directory explicitly.


## Purpose

Compare local alerting export files against live Grafana resources.

## When to use

- Check a raw export directory against Grafana before import or plan work.
- Render the diff as plain text or structured JSON.

## Key flags

- `--diff-dir` accepts the complete export or its `raw/` directory.
- `--output-format json` renders the diff as structured JSON.
- `--json` remains available as a compatibility flag equivalent to `--output-format json`.
- `--dashboard-uid-map` and `--panel-id-map` repair linked alert rules during comparison.

## Examples

```bash
# Compare local alerting export files against live Grafana resources.
grafana-util alert diff --url http://localhost:3000 --diff-dir ./alerts/raw
```

```bash
# Compare local alerting export files against live Grafana resources.
grafana-util alert diff --url http://localhost:3000 --diff-dir ./alerts/raw --output-format json
```

## Related commands

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert import](./alert-import.md)
- [Shared diff JSON contract](../../user-guide/en/diff-json-contract.md)

CLI schema lookup:

- `grafana-util alert diff --help-schema`
- [shared diff JSON contract](../../user-guide/en/diff-json-contract.md)
