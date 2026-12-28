# dashboard restore

## Purpose

`grafana-util dashboard restore ./before --profile dev` previews updates to existing dashboards. It skips missing UIDs. To restore a single Grafana revision instead, see [dashboard history](./dashboard-history.md).

## When to use

Use a Classic or native v2 file or directory to undo an overwrite. Check subsequent edits before restoring.

## Key flags

- `--dry-run` previews updates and is the default. Use `--json` for a machine-readable preview.
- `--yes` writes existing dashboards only.
- `--if-match` requires a matching single-organization preview fingerprint.
- `--backup-dir` saves current dashboards before writing.
- `--use-export-org` routes a Classic backup to existing organizations with Basic auth.

## Examples

```bash
grafana-util dashboard restore ./before --profile dev
# Set FINGERPRINT to the reviewed preview fingerprint before writing.
grafana-util dashboard restore ./before --profile dev --if-match "$FINGERPRINT" --backup-dir ./current --yes
grafana-util dashboard restore ./before/orgs --profile admin --use-export-org
```

## Failure checks

The shortcut runs `import --update-existing-only` with a preview unless you pass `--yes`. The equivalent import command printed by the preview writes immediately when run. For a multi-organization copy use `grafana-util dashboard restore ./before/orgs --profile admin --use-export-org` with Basic auth. Verify the organizations before adding `--yes`. Restoration does not delete new dashboards, rebuild folders or recover permissions.

Use `--resource-namespace` to require native v2 without Classic fallback. For Classic, use `--org-id` with Basic auth to choose a single organization. Use `import` to create missing dashboards.

Preview again if the fingerprint no longer matches.
