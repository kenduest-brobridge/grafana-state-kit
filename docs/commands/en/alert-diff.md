# `grafana-util alert diff`

For contact points, text and JSON show known field names such as `settings.url` and count other changed keys in `unknownChangedFieldCount`. Each nested header map counts as one field. Neither format prints settings values or custom header names. Identical masks do not establish that secrets match.

Use Classic `raw/` JSON from `alert export` for `alert diff` and `alert import`. Native rule snapshots from `status resource export` are redacted inventories for comparison only. To preview one native rule with `workspace import-resource`, supply a complete resource with its `metadata` and `spec`.

Exit code `0` means all compared items match, `1` means differences (including missing items), and `2` means the comparison failed. In CI, stop on `2` and check stderr before using any output. With `--output-format json`, a completed comparison prints one JSON document.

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
- `--output-format text` is the default. Use `--output-format json` for structured JSON.
- `--json` remains available as a compatibility flag equivalent to `--output-format json`.
- `--dashboard-uid-map` and `--panel-id-map` repair linked alert rules during comparison.

## Examples

```bash
# Compare local alerting export files against live Grafana resources.
grafana-util alert diff ./alerts/raw --profile dev
```

```bash
# Compare local alerting export files against live Grafana resources.
grafana-util alert diff ./alerts/raw --profile dev --output-format json
```

## Related commands

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert import](./alert-import.md)
- [Shared diff JSON contract](../../user-guide/en/diff-json-contract.md)

CLI schema lookup:

- `grafana-util alert diff --help-schema`
- [shared diff JSON contract](../../user-guide/en/diff-json-contract.md)
