# Dashboard Operator Handbook

This guide is for operators who need to inventory dashboards, export or import them safely, inspect dependencies, or review drift before a live workspace.

## Who It Is For

- SREs and platform engineers responsible for dashboard inventory, promotion, or review.
- Operators who need dependency checks or export trees before a workspace.
- Teams that want dashboard work to fit into Git, review, and CI flows.

## Primary Goals

- Start from live visibility instead of guessing what exists.
- Understand the export and inspect lanes before replaying files.
- Review drift and dependency shape before import, publish, or delete.

## Before / After

- Before: dashboard work usually started from ad hoc UI clicks, fragile JSON handling, or unclear dependencies.
- After: inventory, inspect, diff, and replay happen in a clearer sequence with reviewable outputs.

## What success looks like

- You know whether the current task belongs in inventory, single-dashboard authoring, export/import replay, summary, dependencies, or policy.
- You can explain which lane you are using before mutating anything.
- You can prove the dashboard is ready to replay or publish before you touch live state.

## Failure checks

- If the export tree is incomplete, fix the source path before replaying.
- If inspect output shows missing queries or variables, stop and resolve that before import.
- If you cannot explain what a dependencies output is proving, you are probably in the wrong workflow lane.

## Dashboard Workflow Map

Dashboard subcommands are not a flat feature list. They are organized around different inputs and outcomes:

| Job | Start here | Main input | Main output | Next step |
| --- | --- | --- | --- | --- |
| Find a dashboard | `browse`, `list`, `get` | live Grafana | UID, folder, title, JSON | clone, export, or review |
| Build a local draft | `clone`, `get`, `patch`, `serve` | live dashboard or local JSON | reviewable draft file | `review`, `publish` |
| Publish a draft | `review`, `publish`, `edit-live` | local dashboard JSON | dry-run / publish result | list / get after apply |
| Back up and replay | `export`, `import`, `diff`, `restore` | live Grafana or export tree | `raw/`, `prompt/`, `provisioning/`, `resource-v2/`, `share/` | diff / dry-run / import |
| Inspect dependencies | `summary`, `dependencies`, `variables`, `policy` | live or local dashboard | query, datasource, variable, policy summary | fix dashboard or datasource |
| Recover history | `history list`, `history export`, `history restore` | dashboard UID and version | history list, version artifact, or new revision | review before restore |

If you only have a dashboard UID, start with `get` or `clone`. If you have an export tree, start with `summary` / `diff`, not `import`. Use `prompt/` for human handoff; use `raw/` for replay and audit.

## Draft authoring workflow

Use the authoring lane when the work starts from one dashboard file instead of a full export tree.

- Start from a live source with `dashboard get` or `dashboard clone` when Grafana already has the closest dashboard.
- Use `dashboard serve` when you want a lightweight local preview browser for one draft file, one draft directory, or one generator script output while you edit.
- Use `dashboard review` before mutation to confirm title, UID, tags, folder UID, and any blocking validation issues.
- Use `dashboard patch` when you need to rewrite one local draft in place or write a new patched file.
- Use `dashboard edit-live` when you want to fetch one live dashboard into an external editor, get a review summary with validation blockers, and keep a safe local-draft default instead of immediately mutating Grafana.
- Use `dashboard publish` when the draft is ready to go back through the same import pipeline used by the broader replay path.

Generator-driven teams do not need to stop at an intermediate temp file for every review or publish step.

```bash
# Review one generated dashboard from standard input.
jsonnet dashboards/cpu.jsonnet | grafana-util dashboard review --input - --output-format json
```

```bash
# Publish one generated dashboard from standard input.
jsonnet dashboards/cpu.jsonnet | grafana-util dashboard publish --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --input - --overwrite
```

If you are editing one local draft repeatedly, use `dashboard publish --watch` with a file path instead of `--input -`. Watch mode reruns publish or dry-run after each stabilized save and keeps watching even if one iteration fails validation or the API call.

```bash
# Re-run dry-run publish after each save while editing one local draft.
grafana-util dashboard publish --url http://localhost:3000 --basic-user admin --basic-password admin --input ./drafts/cpu-main.json --dry-run --watch
```

```bash
# Keep one draft open in a lightweight local preview browser while you edit.
grafana-util dashboard serve --input ./drafts/cpu-main.json --port 18080 --open-browser
```

```bash
# Fetch one live dashboard into an external editor and keep the result as a local draft by default.
grafana-util dashboard edit-live --profile prod --dashboard-uid cpu-main --output ./drafts/cpu-main.edited.json
```

`dashboard patch --input -` requires `--output` because standard input cannot be overwritten in place.
If you target Grafana's built-in General folder, `dashboard publish` normalizes that back to the default root publish path instead of sending a literal `general` folder UID.
`dashboard serve` is intentionally a lightweight preview/document-inspection surface, not a full embedded Grafana renderer.

## History and recovery

When you are trying to recover a known-good dashboard version, use the history lane instead of rebuilding JSON by hand.

- [dashboard history](../../commands/en/dashboard-history.md)
- `dashboard history list` shows the recent revisions for one dashboard UID.
- [dashboard restore](../../commands/en/dashboard-restore.md): `grafana-util dashboard restore ./before --profile dev` previews updates from a local backup. Check for later edits before adding `--yes`. Missing dashboards are skipped.
- Import and restore automatically back up dashboards before overwriting them. Use `--backup-dir ./before` to choose a new location. Save previews outside the input. For import, review `--overwrite --dry-run --json > preview.json`, then replace those options with `--overwrite --if-match @preview.json` to write. For restore, preview with `--json > preview.json` and replace it with `--yes --if-match @preview.json` after review.
- `dashboard history restore` copies one historical version forward as a new latest Grafana revision entry. Use `grafana-util dashboard history restore --help-full` for all connection options.
- `dashboard history export` writes a reusable revision-history artifact for review or CI.

History restore is not a destructive overwrite. The selected historical version stays in history, and the restored copy becomes the new current revision.

> **Operator-First Design**: This tool treats dashboards as version-controlled assets. The goal is to move and govern dashboard state safely, with enough visibility to decide whether a file is ready to replay, patch, or promote.

## What This Area Is For

Use the dashboard area for estate-level governance:
- **Inventory**: Understand what exists across one or many organizations.
- **Structured Export**: Move dashboards between environments with dedicated "lanes".
- **Deep Inspection**: Inspect queries and datasource dependencies offline.
- **Drift Review**: Compare staged files against live Grafana before applying.
- **Preview changes**: Use `--overwrite --dry-run` to review import updates. Removing `--dry-run` writes immediately.

---

## 🔎 Inspection workflows

If your goal is not export or import, but understanding what a dashboard currently looks like, which dependencies it carries, and how variables resolve, start here.

- `dashboard summary`: review dashboard structure, queries, and datasource usage from live Grafana or a local export.
- `dashboard variables`: verify variables, datasource choices, and URL-scoped inputs.
- `dashboard dependencies`: trace relationships between dashboards, variables, datasources and alerts from live Grafana or a local export, and export a Mermaid or DOT graph.

Common cases:

- checking whether one panel resolves the intended variables and datasources
- reviewing query/dependency structure before making changes

---

## Backup and sharing

Keep the complete directory for backups. For one dashboard, use `--dashboard-uid` and choose `--model classic` or `--model v2`. The default keeps datasource references. Add `--share-externally` to let the recipient choose datasources during Grafana import. Explicit v2 requires the stable API.

```bash
# Back up dashboards from dev.
grafana-util dashboard export --profile dev --output-dir ./dashboards
# Share one dashboard with selectable datasources.
grafana-util dashboard export --profile dev --dashboard-uid cpu --model classic --share-externally --output-dir ./out
```

When importing into one organization, map fixed datasource UIDs explicitly. Add `--interactive` to review the mapped dashboards in the terminal. This Classic preview restores folder placement from the index. After review, keep `--overwrite` and remove `--dry-run` to write. Change the owning source for file-provisioned or Git Sync dashboards.

```bash
# Preview folder placement and UID mapping before replacing dashboards.
grafana-util dashboard import ./dashboards --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --overwrite --dry-run
```

Repeat the same preview to check for `no_change`. For Classic and native v2 dashboards, pass the same `--map-datasource OLD=NEW` to `dashboard diff` to compare the mapped copy in memory. A single file is detected automatically. For mixed directories use `--input-format auto` on both commands. If import uses Classic options like `--ensure-folders`, use `--input-format raw` on both. For Classic, `--ignore-version` skips only the top-level revision. Folder and query changes remain visible.

| Directory | Purpose | Selection |
| --- | --- | --- |
| `raw/` | Classic replay | Keep the index and folder inventory. |
| `resource-v1/`, `resource-v2/` | Native backup | `--native` adds available stable formats. Native import accepts v2 only. See [automatic routing](../../commands/en/dashboard-import.md). |
| `share/` | Single dashboard | Inspect queries and custom fields before distribution. |
| `prompt/` | **UI Import** | For Grafana Upload JSON. Convert existing files with [raw-to-prompt](../../commands/en/dashboard-convert-raw-to-prompt.md). |
| `provisioning/` | **File Provisioning** | When Grafana should read dashboards from disk via its internal provisioning system. |

If you add `--include-history` to `dashboard export`, the export tree also gains a `history/` subdirectory for each org scope. In `--all-orgs` mode, that becomes one history tree per exported org root.

Use `dashboard history export` when you need a standalone JSON artifact for one dashboard UID. Use `export dashboard --include-history` when you want history artifacts bundled alongside the export tree.

---

## Prompt Placeholder Notes

- `$datasource` is a dashboard variable reference.
- `${DS_*}` is an external-import placeholder created from `__inputs`.
- A prompt dashboard can legitimately contain both forms at once.
- That usually means the dashboard keeps a Grafana datasource-variable workflow while also needing external-import inputs.
- Do not assume `$datasource` automatically means mixed datasource families. In many cases it only means the dashboard is still routing panel selection through one datasource variable.

---

## Staged vs Live: The Operator Logic

- **Staged Work**: Local export trees, validation, offline inspection, and dry-run reviews.
- **Live Work**: Grafana-backed inventory, live diffs, imports, and deletions for API-managed dashboards.

**The Golden Rule**: Start with `list` or `browse` to discover, `export` to a staged tree, `summary` and `diff` to verify, and only then `import` or `delete` after a matching dry-run.

If discovery or plan output shows a Git Sync-managed or file-provisioned dashboard, stop before live mutation. The next step is a repository/PR or provisioning change, not direct dashboard API replay.

---

## Reading Live Inventory

Use `dashboard browse` or `dashboard list` to get a fast picture of the estate.

```bash
# Use dashboard list to get a fast picture of the estate.
grafana-util dashboard list \
  --url http://localhost:3000 \
  --basic-user admin \
  --basic-password admin \
  --table
```

**Validated Output Excerpt:**
```text
UID                      NAME                                      FOLDER  FOLDER_UID      FOLDER_PATH  ORG        ORG_ID
-----------------------  ----------------------------------------  ------  --------------  -----------  ---------  ------
rYdddlPWl                Node Exporter Full for Host               Demo    ffhrmit0usjk0b  Demo         Main Org.  1
spring-jmx-node-unified  Spring JMX + Node Unified Dashboard (VM)  Demo    ffhrmit0usjk0b  Demo         Main Org.  1
```

**How to Read It:**
- **UID**: Stable identity for automation and deletion.
- **FOLDER_PATH**: Where the dashboard is organized.
- **ORG/ORG_ID**: Confirms which organization owns the object.

---

## Inventory and Get: Confirm the Target First

Dashboard work often starts from a fuzzy clue: a screen, a folder, a team name, or an incident note. Do not start by exporting the whole estate or publishing a local file. First identify the dashboard UID, folder, org, and title.

Use `dashboard browse` when the folder view matters, `dashboard list` when you need sortable inventory, and `dashboard get` when you need the full JSON for one UID. Once you know the target, decide whether to `clone` it into a draft, `export` it into the replay lane, or use `summary` / `dependencies` for impact review.

If `list` or `browse` misses a dashboard you expected, check profile, org scope, folder permissions, and token visibility. An empty result does not prove the dashboard does not exist.

## Choose The Export Lane

`dashboard export` does not produce just one JSON shape. It serves CLI replay, human UI import, and Grafana provisioning. Choosing the wrong lane makes review and handoff harder.

- `raw/`: for `dashboard import`, `dashboard diff`, audit, and disaster recovery. Inspect the files before committing.
- `prompt/`: for Grafana UI Upload JSON handoff. This is a human handoff artifact, not the primary CLI replay source.
- `provisioning/`: for Grafana file provisioning. This is a deployment projection, not a replacement for raw review.

If you are handing one dashboard to a person for manual UI import, `prompt/` is easier to use than `raw/`. If CI needs diff, dry-run, or replay, use `raw/`. If the target is GitOps or a mounted provisioning directory, use `provisioning/`.

For Git Sync-owned folders, keep the dashboard JSON in the synced repository and let Grafana apply it from there. `raw/` export can still be the review or migration evidence, but it should not become a shortcut around the Git-owned workflow.

## Review / Publish: A Draft Must Be Explainable

`dashboard review` and `dashboard publish` form a gate: first decide whether the draft is safe to send, then decide whether to write live state. Review at least the title, UID, folder UID, tags, datasource references, variables, and blocking issues. If you cannot explain where the JSON came from, which UID it will replace, and which folder it will land in, do not publish it.

Use `dashboard publish --dry-run` before PRs or manual change windows. Use `--watch` while iterating on the same local draft. After publishing, verify live state with `dashboard get` or `dashboard list` instead of trusting only the publish output.

## Analysis

`dashboard summary`, `dependencies`, `variables`, and `policy` are not side features. They answer common review questions: which datasources does this dashboard query, do variables change query behavior, and does policy allow production promotion?

When the review question is structural, start with `summary`, `variables`, and `dependencies` before making a change.

## When To Use Command Reference

This chapter helps you choose the workflow. Once you know which command you need, use the command reference for exact flags, output formats, and complete examples:

- [dashboard command overview](../../commands/en/dashboard.md)
- [dashboard browse](../../commands/en/dashboard-browse.md)
- [dashboard get](../../commands/en/dashboard-get.md)
- [dashboard clone](../../commands/en/dashboard-clone.md)
- [dashboard clone-folder](../../commands/en/dashboard-clone-folder.md)
- [dashboard list](../../commands/en/dashboard-list.md)
- [dashboard export](../../commands/en/dashboard-export.md)
- [dashboard import](../../commands/en/dashboard-import.md)
- [dashboard convert raw-to-prompt](../../commands/en/dashboard-convert-raw-to-prompt.md)
- [dashboard patch](../../commands/en/dashboard-patch.md)
- [dashboard serve](../../commands/en/dashboard-serve.md)
- [dashboard edit-live](../../commands/en/dashboard-edit-live.md)
- [dashboard review](../../commands/en/dashboard-review.md)
- [dashboard publish](../../commands/en/dashboard-publish.md)
- [dashboard delete](../../commands/en/dashboard-delete.md)
- [dashboard diff](../../commands/en/dashboard-diff.md)
- [dashboard summary](../../commands/en/dashboard-summary.md)
- [dashboard variables](../../commands/en/dashboard-variables.md)
- [dashboard history](../../commands/en/dashboard-history.md)
- [dashboard policy](../../commands/en/dashboard-policy.md)
- [dashboard dependencies](../../commands/en/dashboard-dependencies.md)
- [full command index](../../commands/en/index.md)

---

## Common Commands

| Command | Full Example with Arguments |
| :--- | :--- |
| **List** | `grafana-util dashboard list --all-orgs --show-sources --table` |
| **Export** | `grafana-util export dashboard --output-dir ./dashboards --overwrite --progress` |
| **Export + History** | `grafana-util export dashboard --output-dir ./dashboards --include-history --overwrite --progress` |
| **Raw to Prompt** | `grafana-util dashboard convert raw-to-prompt --input-dir ./dashboards/raw --output-dir ./dashboards/prompt --overwrite --progress` |
| **Import** | `grafana-util dashboard import ./dashboards/raw --profile dev --overwrite --dry-run --table` |
| **Diff** | `grafana-util dashboard diff ./dashboards/raw --profile dev --input-format raw` |
| **Dependencies** | `grafana-util dashboard dependencies --input-dir ./dashboards/raw --input-format raw --output-format text` |
| **Delete** | `grafana-util dashboard delete --uid <UID> --url <URL> --basic-user admin --basic-password admin` |
| **Variables** | `grafana-util dashboard variables --dashboard-uid cpu --profile dev --output-format table` |
| **Patch** | `grafana-util dashboard patch --input <FILE> --name "New Title" --output <FILE>` |
| **Publish** | `grafana-util dashboard publish --input <FILE> --url <URL> --basic-user admin --basic-password admin` |
| **Clone** | `grafana-util dashboard clone --source-uid <UID> --output <FILE> --url <URL>` |
| **Clone Folder** | `grafana-util dashboard clone-folder --source-folder-uid <UID> --target-folder-uid <UID> --dry-run --table --url <URL>` |

---

## Operator Examples

### 1. Export Progress
Use `--progress` for a clean log during large estate exports.
```bash
# Use --progress for a clean log during large estate exports.
grafana-util export dashboard --output-dir ./dashboards --overwrite --progress
```
**Output Excerpt:**
```text
Exporting dashboard 1/7: mixed-query-smoke
Exporting dashboard 2/7: smoke-prom-only
...
Exporting dashboard 7/7: two-prom-query-smoke
```

### 2. Dry-Run Import Preview
Always confirm the destination action before mutation.
```bash
# Always confirm the destination action before mutation.
grafana-util dashboard import ./dashboards/raw --profile dev --dry-run --table
```
**Output Excerpt:**
```text
UID                    DESTINATION  ACTION  FOLDER_PATH                    FILE
---------------------  -----------  ------  -----------------------------  --------------------------------------
mixed-query-smoke      exists       update  General                        ./dashboards/raw/Mixed_Query_Dashboard.json
subfolder-chain-smoke  missing      create  Platform / Team / Apps / Prod  ./dashboards/raw/Subfolder_Chain.json
```
- **ACTION=create**: New dashboard will be added.
- **ACTION=update**: Existing live dashboard will be replaced.
- **DESTINATION=missing**: No live dashboard currently owns that UID, so the import would create a new record.
- **DESTINATION=exists**: The UID already exists in Grafana, so the import would target that live dashboard.

### 3. Provisioning-Oriented Comparison
Compare your local provisioning files against live state.
```bash
# Compare your local provisioning files against live state.
grafana-util dashboard diff ./dashboards/provisioning --profile dev --input-format provisioning
```
**Output Excerpt:**
```text
--- live/cpu-main
+++ export/cpu-main
-  "title": "CPU Overview"
+  "title": "CPU Overview v2"
```

---
[⬅️ Previous: Architecture & Design](architecture.md) | [🏠 Home](index.md) | [➡️ Next: Datasource Management](datasource.md)
