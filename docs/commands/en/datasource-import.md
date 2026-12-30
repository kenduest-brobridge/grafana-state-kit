# datasource import

Imports preview by default. Use `--yes` to write without replacing existing items. `--overwrite` writes immediately, including updates to existing items. To preview those changes, use `--overwrite --dry-run`.

`--overwrite` can increment the Grafana datasource version even when `datasource diff` shows no visible changes. Skip the update if the settings match and you have no secrets to rotate. Exported settings cannot verify secret values.

If a batch stops during writes, stderr lists acknowledged writes, the current item and the number of later items not attempted. Read back the current item before retrying.
Counts cover planned writes within one organization.

Pass the directory directly or use `--input-dir`. Choose one input only.

```bash
# Save a replacement preview outside the input directory.
grafana-util datasource import ./datasources --profile dev --overwrite --dry-run --json > preview.json
```

## Overwrite and recovery

On export, `--overwrite` replaces local files. On import, it writes to Grafana. Before updating existing matches, the CLI saves their current settings in a private `before-*` directory beside the input. Use `--backup-dir NEW` to choose an unused directory outside the input.

To check for changes since preview, review `preview.json` and use its top-level `ifMatch` on the write. This check is optional and excludes secrets. It cannot be combined with `--create-missing-orgs`.

```bash
# Write after review, using a new backup directory.
grafana-util datasource import ./datasources --profile dev --overwrite --if-match @preview.json --backup-dir ./before
```

To recover, import the backup root as inventory on the same target. Keep the original organization selection, including `--use-export-org` for a routed backup. Preview with a fresh file before writing.

```bash
# Save a recovery preview for data sources.
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > recovery.json
```

After review, replace `--dry-run --json > recovery.json` with `--if-match @recovery.json` and keep `--overwrite`. Recovery leaves newly created datasources in place. It stops if a saved target is missing or the original server, organization or datasource identity no longer matches.

The backup excludes passwords and tokens. Updates from it keep current secrets unless you supply replacements. For a regular export with placeholders, supply all required values separately.

## Purpose
Import datasource inventory through the Grafana API.

## When to use
Use this when you have a local datasource bundle or provisioning tree and want to push it into Grafana, either live or as a dry run.

## Import recovery

Compare the backup with Grafana, then reimport it on the original target. For a combined export, keep `--use-export-org` on both import commands. The optional `--if-match` cannot be combined with `--create-missing-orgs`. Recovery stops on a target or identity mismatch. It keeps current secrets and leaves newly created datasources intact.

```bash
# Save a recovery preview for data sources.
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > recovery.json
# Review the preview before writing.
grafana-util datasource import ./before --profile dev --overwrite --if-match @recovery.json
```

## Key flags
- `--input-dir`: source path for inventory or provisioning input.
- `--input-format`: choose `inventory` or `provisioning`.
- `--org-id`, `--use-export-org`, `--only-org-id`, `--create-missing-orgs` control cross-org routing. Creating organizations requires `--yes` even with `--overwrite`.
- `--overwrite`, `--update-existing-only`, `--require-matching-export-org`, `--backup-dir NEW`, `--if-match @preview.json`: import and recovery controls.
- `--secret-values`: resolve placeholder secrets during import.
- `--secret-values-file`: resolve placeholder secrets from a JSON file during import.
- `--dry-run`, `--table`, `--json`, `--output-format`, `--no-header`, `--output-columns`, `--list-columns`, `--progress`, `--verbose`: preview and reporting controls. Use `--output-format interactive` for a read-only terminal review, or `--output-columns all` for the full dry-run table.
- dry-run output can include `target_uid`, `target_version`, `target_read_only`, and `blocked_reason` so read-only or provisioned targets are visible before live import.

## Examples
```bash
# Import datasource inventory through the Grafana API.
grafana-util datasource import --profile admin --input-dir ./datasources --table
```

```bash
# Review datasource import actions interactively before live import.
grafana-util datasource import --profile admin --input-dir ./datasources --output-format interactive
```

```bash
# Import datasource inventory through the Grafana API.
grafana-util datasource import --profile admin --input-dir ./datasources --use-export-org --only-org-id 2 --create-missing-orgs --json
```

## Before / After

- **Before**: importing datasource bundles usually meant manually reconciling files, orgs, and secrets before touching Grafana.
- **After**: one import command can preview the plan, reconcile org routing, and then push the bundle with the right guardrails.

## What success looks like

- the import preview shows which orgs and datasources will change
- interactive dry-run output lets an operator inspect each action, blocker, warning, and review hint without exposing secret values
- updates use target datasource UIDs and show target version/read-only evidence
- provisioning and inventory inputs both route correctly
- secrets are resolved before the live import, not after the damage is done

## Failure checks

- if the import touches the wrong org, verify the routing flags before trying again
- if the plan is incomplete, confirm the `--input-format` and whether the bundle is inventory or provisioning
- if dry-run reports `blocked-read-only`, the target datasource is likely managed by Grafana provisioning and must be changed at its source
- if secrets stay unresolved, check the placeholder names in `secureJsonDataPlaceholders` and the keys provided through `--secret-values` or `--secret-values-file`

## Related commands
- [datasource list](./datasource-list.md)
- [datasource export](./datasource-export.md)
- [datasource diff](./datasource-diff.md)
