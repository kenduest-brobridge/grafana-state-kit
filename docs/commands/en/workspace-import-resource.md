# `grafana-util workspace import-resource`

## Purpose

Preview a single native Grafana JSON file. Add `--apply` to create it. To replace an existing spec, also choose an unused backup path.

## Examples
```bash
# Preview the region resource without writing.
grafana-util workspace import-resource region.json --profile lab
# Write the region resource to lab.
grafana-util workspace import-resource region.json --profile lab --apply
# Back up the current resource before updating it.
grafana-util workspace import-resource region.json --profile lab --apply --backup-file previous.json
```

## Input
Use `dashboard.grafana.app/v2` for Variable or `rules.alerting.grafana.app/v1beta1` for AlertRule, RecordingRule or RuleSequence. The API version in the file selects the route. Status inventories cannot be imported. A minimal example for a custom variable follows.

```json
{
  "apiVersion": "dashboard.grafana.app/v2",
  "kind": "Variable",
  "metadata": {"name": "region", "namespace": "default"},
  "spec": {"kind": "CustomVariable", "spec": {
    "name": "region", "query": "east,west", "current": {"text": "east", "value": "east"},
    "options": [], "multi": false, "includeAll": false, "hide": "dontHide",
    "skipUrlSync": false, "allowCustomValue": true
  }}
}
```

Use the complete spec. Keep only name, namespace, optional uid and resourceVersion, and the grafana.app/folder annotation in metadata. Rules require a folder. Folder variable names use `name--folderUID`. The target organization must match the namespace (default for org 1, org-ID otherwise).

## Key flags
- `--dry-run`: default. Read the target and show changed field names. Grafana performs final admission checks on write.
- `--apply`: recheck the current target, write once and verify. An unchanged spec skips the write.
- `--backup-file`: save the previous spec before updating. Protect this file as sensitive plaintext. Preview it with the same command to restore, then apply with a fresh backup path.
- `--if-match`: optional. Pass the preview fingerprint to stop if the file, target or live version changed since preview. Without it, apply uses a fresh read and any UID or version constraints supplied in the file.

An empty or malformed write response leaves the outcome uncertain even if a subsequent read finds the desired settings. On a conflict or uncertain result, inspect the live object and preview again. The command never retries the write or deletes a resource.

## Restore the previous spec

Use a new file in an existing private directory. If backup creation fails, no update is sent. Discard incomplete files. After an update, preview the saved spec and confirm the target before restoring. The second backup preserves the state you are replacing.

```bash
# Preview restoration from the backup.
grafana-util workspace import-resource previous.json --profile lab
# Restore the backup and keep a copy of the current state.
grafana-util workspace import-resource previous.json --profile lab --apply --backup-file before-restore.json
# Preview restoration from the backup.
grafana-util workspace import-resource previous.json --profile lab
```

The final preview should show `unchanged`. To detect intervening changes, pass the first command's fingerprint with `--if-match` on the second command.

## Related commands
- [workspace](./workspace.md)
