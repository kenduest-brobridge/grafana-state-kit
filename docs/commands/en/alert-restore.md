# `grafana-util alert restore`

`[REDACTED]` keeps the current target secret for the same UID, type and field. It cannot undo a secret rotation. If the target lacks that secret, supply it in a private copy and preview again.

## Purpose

`grafana-util alert restore ./alerts-before --profile dev` previews recovery from a Classic backup. It updates matching resources only and skips missing resources.

Preview only missing rules with `grafana-util alert import ./alerts-before/raw/rules --profile dev --missing-only`. Existing resources are skipped. Review the proposed creations before adding `--yes`. See [alert import](./alert-import.md) for supported resource types.

## When to use

Use the backup from an overwrite to recover earlier settings. Check for later edits and review the notification policy tree before writing. Restoring a backup does not delete newly created resources or recover secrets Grafana withheld.

## Key flags

- `--json` prints the preview to stdout. Redirect it to a file outside the backup.
- `--yes` requires `--if-match @preview.json` or the raw SHA-256 fingerprint from the preview’s top-level `ifMatch`. Use a fresh restore preview even if you have the original import preview.
- Before overwriting, the CLI creates a `before-*` directory (owner-only on Unix) beside the input or its enclosing indexed export. Use `--backup-dir` to choose a new directory outside the input. Preview creates no backup.

## Examples

```bash
# Save a recovery preview for alerting resources.
grafana-util alert restore ./alerts-before --profile dev --json > preview.json
```

Review the resources and skipped items in `preview.json` before continuing.

```bash
# Restore alerting resources using the reviewed preview.
grafana-util alert restore ./alerts-before --profile dev --if-match @preview.json --yes
```

## Failure checks

The CLI rechecks visible contact point settings before each update. If they changed, compare the source and backup separately with `alert diff` on the same target and preview again. Earlier updates may have succeeded. A change after the final check or behind an unchanged mask may go undetected.

## Related commands

- [alert import](./alert-import.md)
- [alert diff](./alert-diff.md)
