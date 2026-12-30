# Best Practices & Real-World Recipes

This chapter provides practical solutions for common Grafana operational headaches. The goal is not just to show a command, but to show when to use it, what success looks like, and what to check when the workflow goes sideways.

Read each recipe as a small case study. Start from the problem statement, check whether the "use this when" section matches your environment, then run the command only after the lane and expected result make sense. The command is the last piece, not the whole recipe.

## Who It Is For

- Operators who want proven workflow patterns instead of starting from a blank shell.
- Teams standardizing migration, recovery, and review playbooks.
- People who need success criteria and failure checks beside each example.

## Primary Goals

- Turn common operational problems into reusable playbooks.
- Show what “good output” looks like before you continue.
- Call out when a lane or workflow is the wrong fit for the job.

## Before / After

- Before: operator examples looked like an unstructured command dump.
- After: each recipe shows the problem, the safe path, the expected result, and the failure points to check first.

## What success looks like

- You can copy a recipe and understand which step is safe to try first.
- You know what result would prove the workflow worked.
- You know which failure should stop the flow before live mutation.

## Failure checks

- If the recipe assumes the wrong source lane, stop and adjust before continuing.
- If the output or preview differs from the intended result, verify the staging inputs before you mutate live state.
- If the example feels too thin for your task, switch to the command reference for exact flags.

---

## Handling Interrupted Imports And Recovery

### When to use --yes

Imports preview by default. Use `--overwrite` to create or update directly and `--overwrite --dry-run` to preview replacements. Alert overwrites still require `--if-match`.

| Operation | When to add `--yes` |
| --- | --- |
| Dashboard, Alert and Datasource import | Create only. Dashboard and Datasource also require confirmation to create organizations |
| Dashboard and Alert restore | Write changes to existing items only |
| Access team | Alone, create missing teams only. Use `--overwrite --yes` for membership removals |
| Access user | Add it to `--overwrite` only for team membership removals |
| Access org and service-account | Use `--overwrite` directly. These reject `--yes` alone |

### Check creations after interruption

Before the first creation, stderr prints the private journal path. Look for `grafana-created-*.jsonl` under `$XDG_STATE_HOME/grafana-util/imports/` or, by default, `~/.local/state/grafana-util/imports/`. Success removes only the current journal. If the CLI cannot safely save an intent, it stops before sending that request.

Match entries by `op`. An `intent` alone means the outcome is unknown. The request may never have left the client or may already have succeeded. A `confirmed` entry records a successful response. Use the original profile and organization to check live resources before retrying or cleaning up. Match UIDs or row references such as `row:2` against the original input in its original order. Pre-write checks cannot lock out other writers.

For `(path omitted) route=…`, compare the short code with previous write summaries and journals. It distinguishes subpaths on one host without including credentials or query parameters. Verify the original profile as well.

### Inspect State And Compare Backups

Imports do not roll back automatically after an interruption. Before mutating matched records, every overwrite import saves the previous state into a private `before-*` sibling directory or the new `--backup-dir ./before` path. Start by comparing that backup against live Grafana. For dashboards, alerts, and datasources, `diff` exits `0` when equal, `1` when changed, and `2` on error. Access user, team, org and service-account each have a `diff` command. Access returns `0` after a successful comparison even when items differ, and `1` on a runtime error. Read the differences and preview the import to confirm which records would change. Choose the command for your backup below.

```bash
# Compare dashboard content without revision numbers.
grafana-util dashboard diff ./before --profile dev --ignore-version
# Compare live alerting resources with the local files.
grafana-util alert diff ./before --profile dev
# Compare live data sources with the local files.
grafana-util datasource diff ./before --profile dev
```

### Decide Whether To Retry Or Recover

All imports preview by default while `--overwrite` writes directly. Preview the original import again and check for intervening edits before retrying. Switch to `./before` recovery when live records changed unexpectedly and need their prior state. Dashboards and alerts recover existing records with `restore` and recreate supported missing records with `import --missing-only` after previewing. Datasources and access resources have no `restore` command and can reimport `./before` with `--overwrite --dry-run` before `--overwrite`.

### Resolve Drift Conflicts

Write every preview to a fresh file outside the input directory, then check the profile, organization and proposed changes. The write summary on stderr shows the server origin without the URL path. Alert overwrites and restores require `--if-match`, while dashboard, datasource, and access accept it optionally. If `--if-match` rejects a stale digest or recovery stops on a missing identity or destination mismatch, re-diff, inspect live changes, and generate a new preview before writing.

```bash
# Save a recovery preview for dashboards.
grafana-util dashboard restore ./before --profile dev --json > dashboard-recovery.json
# Check the dashboard preview before writing.
grafana-util dashboard restore ./before --profile dev --yes --if-match @dashboard-recovery.json

# For an alert backup, use this separate procedure.
grafana-util alert restore ./before --profile dev --json > recovery.json
# Review the preview before writing.
grafana-util alert restore ./before --profile dev --yes --if-match @recovery.json

# For a datasource backup, use this separate procedure.
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > ds-recovery.json
# Review the preview before writing.
grafana-util datasource import ./before --profile dev --overwrite --if-match @ds-recovery.json
```

### Recover team membership

For an Access team backup, use the original organization. Compare the preview with the live roster. If the write summary says `(path omitted)`, verify the full path in the profile, especially when several instances share a host. Use the fingerprint in shared environments and automation.

```bash
# Preview recovery of teams and memberships.
grafana-util access team import --input-dir ./before --profile admin --overwrite --dry-run --json > recovery.json
# Check the proposed removals before using --yes.
grafana-util access team import --input-dir ./before --profile admin --overwrite --if-match @recovery.json --yes
```

Omit `--yes` when there are no removals. For other backup types, see [users](../../commands/en/access-user.md), [organizations](../../commands/en/access-org.md) and [service accounts](../../commands/en/access-service-account.md).

### Check Outcomes And Sensitive Data

Recovery never removes newly created records and never restores datasource secrets or service-account tokens. Datasource recovery keeps current secrets in place, org-scoped user recovery omits the Team Admin role, and membership removals require `--yes` after verifying impacted members. Check the `diff` output for remaining changes, especially for Access.

## Recipe 1: Moving dashboards between environments

Use a Classic export directory for the CLI. The `prompt/` files are for Grafana's web importer. The examples assume two configured profiles, `dev` and `stage`. Keep the destination profile explicit when switching servers.

```bash
# Export dashboards from dev to a local directory.
grafana-util dashboard export --profile dev --output-dir ./dev-assets
# Preview the import into staging.
grafana-util dashboard import ./dev-assets --profile stage --dry-run
```

Check the target, dashboard UIDs and folders. If the preview is correct, replace `--dry-run` with `--yes` and repeat the import. Existing UIDs are protected by default. For the default `./dashboards` directory, omit `--output-dir` on export and pass `./dashboards` to import. Use a fresh directory for each backup you want to keep.

### When folders or datasource UIDs differ

This example preserves exported folders and maps the source UID to a verified target UID. Omit `--ensure-folders` if everything belongs in General. Omit `--map-datasource` if the UIDs already match.

```bash
# Preview folder creation and the staging data source mapping.
grafana-util dashboard import ./dev-assets --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --dry-run
```

Keep the same options when writing. For a mixed backup, choose `--input-format raw` for both diff and import when preserving Classic folders. Check `selected=` on stderr. For a separate content check use `grafana-util dashboard diff ./dev-assets --profile stage --map-datasource prom-dev=prom-stage`.

### Updating existing dashboards

The recovery preview printed after a backup keeps the explicit destination `--profile`. Check the target before running it. Reuse the same configuration file and connection overrides because the command omits URLs and credentials.

Preview with `--overwrite --backup-dir ./before --dry-run`. Review the proposed command with `--if-match` before running it. To undo an overwrite, preview `grafana-util dashboard restore ./before --profile stage`. Use the same profile and check for newer edits before adding `--yes`. Restore skips missing dashboards. To recreate one, preview an import of that dashboard from the original backup.

---

## Recipe 2: Auditing Dependencies Before Import

**Problem**: Importing a dashboard without its required datasource results in broken panels and misleading "successful" imports.

**Before**: Import appears to succeed, but the first real signal is a broken dashboard after replay.

**After**: Missing datasource dependencies are visible before import, while there is still time to fix mapping or target inventory.

**Solution**: Run a **pre-import inspection**.

```bash
# Generate a report of all required datasources in your export tree
grafana-util dashboard dependencies --input-dir ./backups/raw --input-format raw --output-format text
```

**What to check**: Ensure every datasource listed in the dependency report exists in your target Grafana's `datasource list`.

**Use this when**: you are preparing an import, validating a promotion bundle, or checking whether a dashboard export is portable enough for another environment.

**Success looks like**:

- every required datasource UID is present in the target
- missing dependencies are known before import time
- you can explain which dashboards are blocked and why

**If it fails, check**:

- whether the target environment uses different datasource naming or UID conventions
- whether you exported the correct lane
- whether the target credentials can list the datasources you expect

---

## Recipe 3: Mass Tagging/Renaming (Surgical Patching)

**Problem**: You need to add a tag such as `ManagedBySRE` to many dashboards at once without hand-editing every file.

**Before**: A simple bulk workspace turns into manual JSON edits or a risky script with no preview.

**After**: The patch stays mechanical, reviewable, and previewed before live replay.

**Solution**: Use `patch` in a loop, then preview the result before replaying it.

```bash
# Apply the same local tag patch to every raw dashboard file.
for file in ./dashboards/raw/*.json; do
  grafana-util dashboard patch --input "$file" --tag "ManagedBySRE" --output "$file"
done

# Preview the replay before any live dashboard changes.
grafana-util dashboard import ./dashboards/raw --profile dev --overwrite --dry-run --table
```

**Use this when**: the structural workspace is local and mechanical, and you want to keep the update reviewable.

**Do not use this when**: the patch logic is so complex that a loop hides too much risk, or when the right answer depends on live discovery rather than local artifacts.

**Success looks like**:

- the modified files still review cleanly in Git
- repeated patching does not create unexpected drift
- the follow-on import is still previewed with `--dry-run` before live execution

**If it fails, check**:

- whether your loop is patching the right lane and file set
- whether the patch should have targeted `prompt/` rather than `raw/`
- whether the import should be previewed first with `--dry-run`

---

## Recipe 4: Verifying Alert Routing Logic

**Problem**: Complex notification policies make it hard to know where an alert will land.

**Solution**: Use `preview-route` to simulate matches.

```bash
# Simulate one critical alert label set against the desired route tree.
grafana-util alert preview-route \
  --desired-dir ./alerts/desired \
  --label service=order \
  --severity critical
```

**Goal**: Verify that the `receiver` in the output matches your intended Slack channel or PagerDuty service.

**Use this when**: labels or notification policies are changing and you want a deterministic answer before anyone assumes the route is correct.

**Success looks like**:

- the resolved receiver matches the intended destination
- labels that should distinguish critical paths actually do
- route previews are reviewed before a plan/apply step

**If it fails, check**:

- whether the labels in the preview match the labels your rules will actually emit
- whether the desired alert files and notification policies are in sync
- whether the issue is route logic versus rule classification

---

## Expert Tips

- **UID consistency**: Always define stable `uid`s in your JSON. Do not rely on incremental `id`s.
- **Dry-run everything**: Use `--dry-run` to see the `ACTION=update` vs `ACTION=create` preview before making live changes.
- **Git integration**: Only commit the `raw/` and `desired/` directories to Git. These are your canonical sources.
- **Credential reality check**: Before blaming the recipe, verify that the chosen credential can really see the org, folder, or admin surface you are operating on.
- **Role split**: Use the handbook for workflow choice and the command reference when you need the exact flags for one step.

---
[⬅️ Previous: Technical Reference](reference.md) | [🏠 Home](index.md) | [➡️ Next: Troubleshooting & Glossary](troubleshooting.md)
