# `grafana-util alert import`

When a mixed backup includes an unsupported creation, `--missing-only` stops the batch. Review the listed counts and preview a suggested subdirectory on the same target. The preview does not resolve dependencies for other directories.

For a new contact point, replace `[REDACTED]` with the target secret in a private copy outside version control. On update, keep the marker to retain a matching secret or supply a new value to rotate it. A missing or empty masked field stops the batch. Use the reported UID to locate the file.

Use Classic `raw/` JSON from `alert export` for `alert diff` and `alert import`. Native rule snapshots from `status resource export` are redacted inventories for comparison only. To preview one native rule with `workspace import-resource`, supply a complete resource with its `metadata` and `spec`.

For existing rules, `--overwrite` can submit updates even when `alert diff` shows no changes. Check the preview for `would-update` before repeating an import.

When importing a complete export, each file must match its index entry by kind and by UID or name. The single policy tree has no UID. If the index is stale, export again or select just the intended resource directory.

If the CLI reports a write failure, stderr lists acknowledged writes, the current item and the number not attempted. A forced exit may leave no summary. Check the backup and live state before retrying.

If the backup parent is read-only, use `--backup-dir` with a fresh path under a writable directory outside the input. The CLI never switches locations on its own. After a partial write, follow the read-only suggestion on the same target and compare your backup separately. Before each contact point update, the CLI checks for visible changes since preflight. This does not lock the target.
To recover existing rules alone, preview [alert restore](./alert-restore.md) with the backup’s `raw/rules` directory.

Preview only missing rules with `grafana-util alert import ./alerts/raw/rules --profile dev --missing-only`. Existing resources are skipped. Review the proposed creations before adding `--yes`.

To move only rules, point the command at `./alerts/raw/rules` and preview the changes. Restore linked dashboards first. Standalone rules need no dashboard. A full export may include Grafana's default `empty` receiver. If the target lacks it and the bundle supplies no matching contact point, import stops before writing.

Pass the directory directly or use `--input-dir`. Import previews by default. Use `--yes` for creation only. **`--overwrite --if-match @preview.json` writes without `--yes`.** Use `--overwrite --dry-run` to preview replacements.

```bash
# Preview alert changes without writing.
grafana-util alert import ./alerts --profile dev --output-format json
```

Reuse the complete single-organization export directory. If the index and files disagree, check for missing or stale files. To select a subset, inspect it first and pass the resource directory explicitly.


## Purpose

Import alerting resource JSON files through the Grafana API.

## When to use

- Recreate an exported alert bundle in Grafana.
- Update existing alert resources with `--overwrite`.
- Preview import actions before making changes.

## Import recovery

Alert overwrite and restore each require their own preview fingerprint. If the input or live state changes, inspect the differences and preview again. The example saves existing resources in a new directory. To undo this overwrite, preview `alert restore ./before` on the same target. Restore skips missing resources. Preview `import --missing-only` separately for supported creations.

```bash
# Preview updates to existing alerting resources.
grafana-util alert import ./alerts --profile dev --overwrite --dry-run --backup-dir ./before --json > preview.json
# Review the preview before writing.
grafana-util alert import ./alerts --profile dev --overwrite --backup-dir ./before --if-match @preview.json
```

## Key flags

- `--input-dir` accepts the complete export or its `raw/` directory.
- `--overwrite` updates resources with matching identities.
- `--missing-only` can create rules and contact points with stable UIDs and named mute timings. It cannot create templates or the policy tree. Select a supported resource directory if needed. Omit `--overwrite`, `--backup-dir` and `--if-match`.
- `--dry-run` previews the import.
- `--output-format text` is the default preview. With `--overwrite --dry-run`, use `--output-format json` or `--json` to read `ifMatch`. Remove `--dry-run` and preview format flags when writing.
- Overwrites, including the policy tree, require `--if-match @preview.json` (the top-level `ifMatch` field) or the raw SHA-256 fingerprint.
- Before overwriting, the CLI creates a unique `before-*` backup (owner-only on Unix) beside the input or its enclosing indexed export (`export-metadata.json` or `index.json`). Use `--backup-dir "$HOME/alerts-before"` to choose a new directory outside the project and input. Keep it until recovery is verified. Preview creates no backup. Save the preview outside the input.
- The backup contains only resources as they were before updates. Protect the directory and keep secrets separately. Reimporting it cannot remove new resources or recover secrets withheld by Grafana.
- `--dashboard-uid-map` and `--panel-id-map` repair linked alert rules during import.

## Before / After

- Before: recreate alert resources manually or paste JSON back into Grafana one object at a time.
- After: import one export bundle and let the command handle the resource set as a unit.

## What success looks like

- Dry-run output matches the resources you intended to import.
- Live import restores the expected rules, contact points, mute timings, templates, and policies.
- Dashboard-linked alert rules still point at the right dashboards or panels after mapping.

## Failure checks

Grafana 12.0 can export a built-in contact point with an empty UID. Import skips it only when exactly one matching contact point has the same visible settings. Otherwise, import stops before writing. You can still import the `raw/rules` directory separately.

- You can run diff or import from another working directory. Keep the original export path intact. If you rename or relocate the export, verify the index against `raw/` before proceeding.
- If dashboard-linked rules move, supply the dashboard and panel mapping flags before importing.
- Use `--overwrite` only when you expect to overwrite matching live resources.

## Examples

```bash
# Review the replacement preview and its ifMatch value.
grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json
```

```bash
# After reviewing preview.json, keep the same source and target.
grafana-util alert import ./alerts --profile dev --overwrite --backup-dir ./alerts-before --if-match @preview.json
```

## Related commands

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert diff](./alert-diff.md)
- [alert restore](./alert-restore.md)
