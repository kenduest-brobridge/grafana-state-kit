# dashboard restore

## Purpose

`grafana-util dashboard restore ./before --profile dev` previews updates to existing dashboards. It skips missing UIDs. To restore a single Grafana revision instead, see [dashboard history](./dashboard-history.md).

To create only missing dashboards, preview `grafana-util dashboard import ./before --profile dev --missing-only`. Review the selection before adding `--yes`. Existing UIDs are skipped.

## When to use

Use a Classic or native v2 file or directory to undo an overwrite. Check subsequent edits before restoring.

## Key flags

- `--output-format` selects table (default), text or JSON for the preview. `--json` is a shortcut. For one or more existing organizations, the preview returns the same fingerprint in JSON `ifMatch` and on stderr.
- `--yes` writes existing dashboards only.
- The optional `--if-match @preview.json` reads the top-level `ifMatch` for the entire selection. You can also pass the raw SHA-256 fingerprint.
- Before overwriting, the CLI creates a private, uniquely named `before-*` backup beside the input or its enclosing indexed export. `--backup-dir` selects a custom location. Preview creates no backup.
- `--use-export-org` routes a Classic backup to existing organizations with Basic auth.

## Examples

```bash
# Save a recovery preview for dashboards.
grafana-util dashboard restore ./before --profile dev --json > preview.json
# Review preview.json outside the input directory before writing.
grafana-util dashboard restore ./before --profile dev --if-match @preview.json --backup-dir "$HOME/dashboards-current" --yes
# Preview recovery in each original organization.
grafana-util dashboard restore ./before/orgs --profile admin --use-export-org
```

## Failure checks

The shortcut runs `import --update-existing-only` with a preview unless you pass `--yes`. Check for `--yes` in the suggested import command before running it. For a multi-organization copy use `grafana-util dashboard restore ./before/orgs --profile admin --use-export-org` with Basic auth. Verify the organizations before adding `--yes`. Restoration does not delete new dashboards, rebuild folders or recover permissions.

Use `--resource-namespace` to require native v2 without Classic fallback. For Classic, use `--org-id` with Basic auth to choose a single organization.

If interrupted, compare the input and the backup separately on the same target. For Classic, use `dashboard diff --ignore-version` to compare content and check live revisions before retrying. An interrupted request may have succeeded. A forced stop may leave no summary.
