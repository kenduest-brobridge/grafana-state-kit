# `grafana-util workspace apply`

## Purpose

Dashboard writes omit the backup's numeric ID and version. A rule update stays preview-only if the plan shows existing annotations or routing settings that a replacement could clear.

If a selected preview is missing, check the path or rerun your original `workspace preview` command with `--save-plan plan.json`. Inspect the new file before applying. The CLI will not substitute another preview.

Use `--live PLAN` to write a specific saved preview to Grafana. Inspect the plan and confirm the target profile first. A separate review command is optional.

## Key flags
- `--live`: supply the JSON file created by preview with `--save-plan`.
- `--allow-folder-delete` and `--allow-policy-reset`: explicitly allow the corresponding destructive operations.
- `--preview-file` with `--approve`: print a local intent. Existing scripts can add `--execute-live` for live execution. Automatic selection stops if several candidate files exist for a live run.

## Examples
```bash
# Write the saved plan to lab.
grafana-util workspace apply --live plan.json --profile lab
```

## Related commands
- [workspace](./workspace.md)
- [workspace preview](./workspace-preview.md)
- [workspace ci](./workspace.md#ci)
