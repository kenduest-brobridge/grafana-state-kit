# `grafana-util alert import`

For existing rules, `--replace-existing` can submit updates even when `alert diff` shows no changes. Check the preview for `would-update` before repeating an import.

When importing a complete export, each file must match its index entry by kind and by UID or name. The single policy tree has no UID. If the index is stale, export again or select just the intended resource directory.

If a batch stops during writes, stderr lists acknowledged writes, the current item and the number of later items not attempted. Read back the current item before retrying.
To restore rules alone, copy only the affected files from the previous `raw/rules` into an empty directory. Preview with `--replace-existing --dry-run` to check the scope without changing notification settings.

To move only rules, point the command at `./alerts/raw/rules` and preview with `--dry-run`. Restore linked dashboards first. Standalone rules need no dashboard. A full export may include Grafana's default `empty` receiver. If the target lacks it and the bundle supplies no matching contact point, import stops before writing.

Pass the directory directly or use `--input-dir`. Choose one input only. This previews changes. Removing `--dry-run` can write to Grafana.

```bash
# Preview alert changes without writing.
grafana-util alert import ./alerts --profile dev --dry-run --output-format json
```

Reuse the complete single-organization export directory. If the index and files disagree, check for missing or stale files. To select a subset, inspect it first and pass the resource directory explicitly.


## Purpose

Import alerting resource JSON files through the Grafana API.

## When to use

- Recreate an exported alert bundle in Grafana.
- Update existing alert resources with `--replace-existing`.
- Preview import actions before making changes.

## Key flags

- `--input-dir` accepts the complete export or its `raw/` directory.
- `--replace-existing` updates resources with matching identities.
- `--dry-run` previews the import.
- `--json` renders dry-run output as structured JSON.
- `--dashboard-uid-map` and `--panel-id-map` repair linked alert rules during import.

## Before / After

- Before: recreate alert resources manually or paste JSON back into Grafana one object at a time.
- After: import one export bundle and let the command handle the resource set as a unit.

## What success looks like

- Dry-run output matches the resources you intended to import.
- Live import restores the expected rules, contact points, mute timings, templates, and policies.
- Dashboard-linked alert rules still point at the right dashboards or panels after mapping.

## Failure checks

- You can run diff or import from another working directory. Keep the original export path intact. If you rename or relocate the export, verify the index against `raw/` before proceeding.
- If dashboard-linked rules move, supply the dashboard and panel mapping flags before importing.
- Use `--replace-existing` only when you expect to overwrite matching live resources.

## Examples

```bash
# Import alerting resource JSON files through the Grafana API.
grafana-util alert import --url http://localhost:3000 --input-dir ./alerts/raw --replace-existing
```

```bash
# Import alerting resource JSON files through the Grafana API.
grafana-util alert import --url http://localhost:3000 --input-dir ./alerts/raw --replace-existing --dry-run --json
```

## Related commands

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert diff](./alert-diff.md)
