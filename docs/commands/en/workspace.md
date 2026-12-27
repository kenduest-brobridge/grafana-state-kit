# `grafana-util workspace`

## Root

For one variable, alert rule, recording rule or rule sequence, use [import-resource](./workspace-import-resource.md). For a dashboard, datasource or alert backup, start with the corresponding domain's import command and `--dry-run`.

For a workspace, preview the changes, inspect the summary and apply the saved plan only when ready. The second command writes to Grafana. Use the same profile for both steps.

```bash
# Compare the directory with lab and save the plan.
grafana-util workspace preview ./grafana-oac-repo --fetch-live --profile lab --save-plan plan.json
# Write the saved plan to lab.
grafana-util workspace apply --live plan.json --profile lab
```

Keep plans private. Use `scan` to discover files and `test` for additional checks. Reviewer names, approval notes, CI handoff and packaging are optional. Edit Git Sync and file-provisioned dashboards at their source.

## `scan`

Purpose: discover what is in one local workspace or staged package.

## `test`

Purpose: validate whether the local workspace is structurally safe to continue.

## `preview`

Purpose: show what would change from the current workspace inputs.

## `apply`

Purpose: turn a reviewed preview into staged or live apply output. Do not use live apply to overwrite Git Sync-managed or file-provisioned dashboards; update the owning source instead.

## `package`

Purpose: package dashboards, alerts, datasources, and metadata into one local handoff artifact.

## `ci`

Purpose: run optional automation checks for packages, drift and promotion. Use workspace preview and apply for everyday batches.

### Advanced automation

Use these checks when a deployment needs them. Direct resource commands keep their own write protections.

| Task | Command |
| --- | --- |
| Check a dashboard summary against policy | `dashboard policy` |
| Check inputs or alert readiness | `workspace ci input-test`, `workspace ci alert-readiness` |
| Build or inspect local plans | `workspace ci summary`, `workspace ci plan` |
| Record a review or check drift | `workspace ci mark-reviewed`, `workspace ci audit` |
| Validate a package or promotion | `workspace ci package-test`, `workspace ci promote-test` |

Open `grafana-util workspace ci --help` for options. A review record alone does not write changes to Grafana.
