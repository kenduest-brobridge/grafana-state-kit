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

## Recipe 1: Moving dashboards between environments

Use a Classic export directory for the CLI. The `prompt/` files are for Grafana's web importer. The examples assume two configured profiles, `dev` and `stage`. Keep the destination profile explicit when switching servers.

```bash
grafana-util dashboard export --profile dev --output-dir ./dev-assets
grafana-util dashboard import ./dev-assets --profile stage --dry-run
```

Check the target, dashboard UIDs and folders. If the preview is correct, repeat the import without `--dry-run`. Existing UIDs are protected by default. For the default `./dashboards` directory, omit `--output-dir` on export and pass `./dashboards` to import. Use a fresh directory for each backup you want to keep.

### When folders or datasource UIDs differ

This example preserves exported folders and maps the source UID to a verified target UID. Omit `--ensure-folders` if everything belongs in General. Omit `--map-datasource` if the UIDs already match.

```bash
grafana-util dashboard import ./dev-assets --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --dry-run
```

Keep the same options when writing. For a mixed backup, choose `--input-format raw` for both diff and import when preserving Classic folders. Check `selected=` on stderr. For a separate content check use `grafana-util dashboard diff ./dev-assets --profile stage --map-datasource prom-dev=prom-stage`.

### Updating existing dashboards

The recovery preview printed after a backup keeps the explicit destination `--profile`. Check the target before running it. Reuse the same configuration file and connection overrides because the command omits URLs and credentials.

Preview with `--replace-existing --backup-dir ./before --dry-run`. Review the proposed command with `--if-match` before running it. To undo an overwrite, preview `grafana-util dashboard restore ./before --profile stage`. Use the same profile and check for newer edits before adding `--yes`. Restore skips missing dashboards. To recreate one, preview an import of that dashboard from the original backup.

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
grafana-util dashboard import --input-dir ./dashboards/raw --replace-existing --dry-run --table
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
