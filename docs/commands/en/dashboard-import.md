# dashboard import

Check your installed version first. On v0.14.0, always pass `--dry-run` to preview. The following examples use the newer CLI.

Import previews by default. To create dashboards without updating existing UIDs, add `--yes`. **`--overwrite` writes new and existing dashboards without `--yes`.** Use `--overwrite --dry-run` to preview those changes.

To recover existing dashboards from a backup, see [dashboard restore](./dashboard-restore.md).

To create only missing dashboards, preview `grafana-util dashboard import ./before --profile dev --missing-only`. Review the selection before adding `--yes`. Existing UIDs are skipped. Supply a Classic UID or a native v2 `metadata.name`. Use existing organizations and omit overwrite, interactive and folder-path matching options.

## Import dashboards

Check `selected=` on stderr for the format in use. If the Classic preview says new dashboards will go to General, repeat the preview with `--ensure-folders` to check the exported folder layout before writing. This requires a nonempty folder inventory. If `folders.json` is empty and General is intended, omit `--ensure-folders`. For mixed backups with `--ensure-folders`, use `--input-format raw` for both diff and import.

Preview with `grafana-util dashboard import ./dashboards --profile dev`. Use `grafana-util dashboard import --help-full` for all options. After saving a backup, the CLI prints a recovery preview to stderr. Use the same profile and organization when running it.

For one dashboard, pass a Classic JSON file with a UID or a native v2 Dashboard with a name. The CLI isolates the file from its neighbors. Resolve external datasource placeholders in Grafana first.

```bash
# Preview a single Classic dashboard import.
grafana-util dashboard import ./one/share/cpu.classic.json --profile dev
# Select dashboards to overwrite and confirm the changes.
grafana-util dashboard import ./dashboards --profile dev --overwrite --interactive --backup-dir ./before
```

In the terminal, review and select the dashboards to write. Cancel to leave Grafana and the backup path untouched. For Classic, review each selected item before pressing Enter. For v2, move with the arrows, toggle a dashboard with Space, then press Enter and confirm with `y`. Only selected dashboards are backed up and written. Use `--if-match` for separate non-interactive runs.

For a combined export, use Basic auth and existing organizations. Preview with `grafana-util dashboard import ./all --profile admin --use-export-org --update-existing-only --backup-dir ./before`. Add `--yes` to save all matching dashboards under `before/orgs/org_<id>/raw/` before the first write. This Classic workflow rejects `--create-missing-orgs` and `--interactive`. A failure after writing starts may leave earlier organizations updated. Preview recovery on the same server with `grafana-util dashboard import ./before/orgs --profile admin --use-export-org --update-existing-only`. Check later edits before restoring.

For multi-organization backups, preview with `grafana-util dashboard import ./backup --use-export-org`. Empty organizations are skipped, even with `--create-missing-orgs`. Existing dashboards remain in place. To replay an empty native v2 backup, keep the root or the complete `resource-v2/` directory and use a target serving v2. Native v1 is for archival use. A bare empty directory is insufficient.

When importing a combined backup, auto detection checks that each indexed format covers every dashboard once. Explicit `--input-format resource-v2` checks only the v2 entries. If a file is missing, repeated, or belongs to another UID, restore the original files and retry. To import a subset, put just the intended dashboard files in a separate directory and preview it first.

Older backups can contain a dashboard named `index.json` under a folder such as `raw/history/`. Import recognizes the dashboard by its contents. If Classic reports an invalid `meta.folderUid` or duplicate UID in the folder index, check the original export before retrying. Native v2 labels and annotations must be objects when non-null.

Classic preview and import check panel types against the target plugin list, including panels inside collapsed rows. A row itself needs no plugin. For native v2 creates and updates, a missing visualization plugin with an ID ending in `-panel` or an unreadable plugin list produces a warning on stderr. The warning does not stop the import. Verify other custom plugin IDs separately.

Classic preview groups independent dependency failures across dashboards. Permission, connection and unexpected response errors stop the check. Fix the reported problems and preview again.

Preview requires read access. Grafana checks write permission when you import. Classic updates use the target revision read during that command. On a conflict, inspect the latest dashboard before retrying.

Classic create-only imports omit the backup's dashboard version from the write request so a matching revision cannot update an existing UID. Use `--overwrite` only when you intend to update existing dashboards.

Interactive import rechecks reviewed targets before writing. For a separate Classic or native v2 preview, run `grafana-util dashboard import ./backup --profile dev --overwrite --dry-run`. For pending writes without blockers, stderr suggests a POSIX shell command with `--if-match`. Check the target and any custom backup path before running it in the same directory. Supply the same connection via a profile or environment variables. The command omits the URL and credentials. Never automatically execute stderr.

Save the JSON preview outside the input. The optional `--if-match @preview.json` reads its top-level `ifMatch`. You can also pass the raw SHA-256 fingerprint from stderr. This also works with `--update-existing-only`. For Classic `--use-export-org`, use the single top-level fingerprint for all selected existing organizations. Keep the same routing flags. You cannot combine `--if-match` with `--interactive` or `--create-missing-orgs`. When you specify `--org-id` or route by export organization, the CLI checks `/api/org` before accessing the scoped dashboards. A mismatch stops the operation.

If the input, selected format, destination or dashboard revision changed, the guarded import stops before the first write. Preview again and inspect the changes. Omitting `--if-match` uses the current target at import time. Neither mode locks the batch.

Before overwriting Classic or native v2 dashboards, the CLI creates a unique `before-*` backup beside the input. For a nested input, the backup goes beside the enclosing indexed export (`export-metadata.json` or `index.json`). To choose a custom location, use `--backup-dir "$HOME/dashboards-before"` with `--overwrite` or `--update-existing-only`. Choose a new directory outside the project and input with an existing parent. Preview checks the path without writing. Apply saves matching existing dashboards before the first write. The CLI reads back each staged file and stops before writing to Grafana if the bytes differ. On Unix the backup root and files are private to the owner. If no targets exist, no directory is created. Keep the backup until recovery is verified. The CLI does not remove it automatically.

To review recovery, run `grafana-util dashboard import ./before --update-existing-only` against the same destination. Check for later edits and select only the files you need before repeating the preview and using its fingerprint. Classic keeps the current folder unless you specify `--import-folder-uid`. Recovery does not delete newly created dashboards, restore permissions or recreate folders.

If the CLI reports a write failure, stderr lists acknowledged writes, the current item and the number of later items not attempted. A lost response can mean Grafana saved the current item even though the CLI received no confirmation. After an interruption, check the backup and live state before retrying or restoring. A forced exit may leave no summary.

If the backup parent is read-only, use `--backup-dir` with a fresh path under a writable directory outside the input. The CLI never switches locations on its own. After a partial write, follow the read-only suggestion on the same target and compare your backup separately.
For Classic dashboards, preview a single revision with `dashboard history restore` before restoring it.

Classic and native v2 imports check referenced library panels before writing. Restore missing panels on the target first. A permission error means the CLI could not verify the panel. Importing a dashboard does not create library panels or alert rules.

For v2 creates and updates, preview and import check fixed DataQuery datasource UIDs and types in the target organization. Select a profile whose current organization matches the destination namespace. Variable references such as `${source}` stay dynamic. Verify the variable's selections on the target.

Pass the directory directly or use `--input-dir`. Choose one input only.

```bash
# Preview dashboard imports in dev.
grafana-util dashboard import ./dashboards --profile dev --output-format json
```

Reuse the complete single-organization export directory. If the index and files disagree, check for missing or stale files. To select a subset, inspect it first and pass the resource directory explicitly.

If a datasource UID is missing, the export inventory can suggest a unique candidate by name and type. Check the destination before mapping it. Repeat `--map-datasource OLD=NEW` for each fixed UID. The CLI applies each mapping once in memory to Classic datasource UIDs or native v2 DataQuery references. It preserves query text, names, variables such as `$ds` and `[[ds]]`, and the backup files. Use the same mappings when importing. For one organization you can add `--interactive`. Review each selected Classic dashboard and use every mapping in the selection. For v2, include a dashboard using each mapping in your selection. Mapping does not support `--use-export-org`.

```bash
# Preview a fixed datasource UID mapping in stage.
grafana-util dashboard import ./dashboards --profile stage --map-datasource prom-dev=prom-stage --interactive
```

Repeat the preview with the same mapping and `--overwrite --dry-run` to check for `no_change`. For Classic or native v2 dashboards, pass the same `--map-datasource OLD=NEW` to `dashboard diff` to inspect any remaining differences. A Classic batch must not contain two selected files with the same non-empty dashboard UID.

For Classic updates with `--overwrite` or `--update-existing-only`, matching content and folder produce `no_change` without a write. The backup's numeric ID and revision do not trigger an update.

For new dashboards in a raw export, use `--ensure-folders` to restore folder membership from `index.json` and `folders.json`. Without it, an unwrapped dashboard with no folder override can land in General. An explicit `--import-folder-uid` takes precedence. Check `sourceFolderPath` and `folderPath` in the JSON preview.

If an indexed folder or ancestor conflicts with the target, verify its UID and path before retrying. Keep the export tree intact when moving it. Relative raw and provisioning paths can be rebased when the variant index identifies the original directory. Absolute paths outside the input root are rejected.


## Purpose
Import classic dashboard JSON or native dashboard schema v2 resource JSON through the matching Grafana API.

## When to use
Use this when you have a local export tree for dashboards that are owned by Grafana's API state and need to push dashboards back into Grafana, either live or as a dry run. The default `--input-format auto` detects the export lane and selects the matching API. Classic import consumes `raw/` or `provisioning/` inputs; native schema v2 import consumes `resource-v2/` JSON resources when the exact v2 collection endpoint is served. The command does not consume the Grafana UI `prompt/` lane.

Do not use this command to bypass source-owned dashboards. If the target dashboard is managed by Grafana Git Sync or file provisioning, change the repository, PR, or provisioning source and let that workflow deploy it instead of forcing a direct dashboard API import.

## Before / After
- **Before**: import is a blind replay step, and you find folder, org, or schema problems only after the live call.
- **After**: review the proposed overwrites with `--overwrite --dry-run`. Remove `--dry-run` to write.

## Import recovery

Compare the backup with the live dashboards. Use `--ignore-version` to focus on content. `restore` updates matching dashboards and skips missing UIDs. Check for edits made after the overwrite before using the optional fingerprint. If you also need deleted dashboards, use the following commands to review and recreate missing UIDs.

```bash
# Preview which dashboards are missing.
grafana-util dashboard import ./before --profile dev --missing-only
# Review the preview before writing.
grafana-util dashboard import ./before --profile dev --missing-only --yes
```

## Key flags
- `--input-dir`: source directory for a classic lane, an exported `resource-v2/` directory, or a combined export root.
- `--input-format`: defaults to `auto`; choose `raw`, `provisioning`, or the explicit native resource lane `resource-v2` to bypass detection.
- `--resource-namespace`: authoritative App Platform destination namespace for `resource-v2` import. Auto mode infers a single source namespace and uses `default` only when source documents omit it; pass this flag to override the inferred value. Explicit `--input-format resource-v2` uses `default` when the flag is omitted.
- `--local`, `--run`, `--run-id`: read the source dashboard lane from the artifact workspace instead of passing `--input-dir`.
- `--org-id`, `--use-export-org`, `--only-org-id`, `--create-missing-orgs` control cross-org routing. Creating organizations requires `--yes` even with `--overwrite`.
- `--import-folder-uid`: force a destination folder UID.
- `--ensure-folders`, `--overwrite`, `--update-existing-only`: control import behavior.
- `--require-matching-folder-path`, `--require-matching-export-org`, `--strict-schema`, `--target-schema-version`: safety checks.
- `--import-message`: revision message stored in Grafana.
- `--interactive`, `--dry-run`, `--table`, `--json`, `--output-format`, `--output-columns`, `--list-columns`, `--no-header`, `--progress`, `--verbose`: preview and reporting controls. Use `--output-columns all` for the full dry-run table.

## Automatic lane selection

With the default `--input-format auto`, the importer inventories the selected
directory before any mutation. A combined export containing both Classic raw
and resource-v2 artifacts prefers resource-v2 after a bounded
`DashboardList` probe at `/apis/dashboard.grafana.app/v2/namespaces/<namespace>/dashboards?limit=1`.
Only a real `404` permits fallback to that same export root's Classic raw
artifact. Authentication failures, authorization failures, malformed success
payloads, and server errors remain errors. A resource-v2-only input never gets
converted to Classic. The routing decision is written to stderr so JSON dry-run
output on stdout remains valid.

When the source documents contain one non-empty namespace, auto mode uses it.
If they contain conflicting namespaces, pass `--resource-namespace`; documents
without a namespace use `default`. Classic-only routing flags keep a combined
export on its raw lane without probing resource-v2.

## What success looks like
- dry-run shows the expected create/update actions before you touch the live server
- dry-run also surfaces live dashboard target evidence when Grafana already owns the UID, including provisioned or managed-state warnings
- the destination org and folder routing are explicit enough to review
- the selected input lane matches the replay goal: `raw`, `provisioning`, or `resource-v2`, not `prompt`; auto mode reports its choice on stderr
- Git Sync or file-provisioned targets are treated as source-owned and routed back to their repository or provisioning workflow

## Native resource-v2 safety boundary

`--input-format resource-v2` accepts JSON resources with `apiVersion: dashboard.grafana.app/v2`, `kind: Dashboard`, a stable non-empty `metadata.name`, and an object-valued `spec`. It preserves the v2 schema instead of converting it to classic dashboard JSON.

With `--input-format resource-v2`, a `404` from the collection probe at `/apis/dashboard.grafana.app/v2/namespaces/<namespace>/dashboards?limit=1` stops the import without falling back to `/api/dashboards/db`. Once the probe succeeds, a `404` when reading an individual dashboard means the importer plans to create it, or skip it with `--update-existing-only`. Authentication and authorization failures stop the import.

Resource-v2 import is single-namespace. The following classic routing and validation flags are incompatible: `--org-id`, `--use-export-org`, `--only-org-id`, `--create-missing-orgs`, `--require-matching-export-org`, `--require-matching-folder-path`, `--ensure-folders`, `--strict-schema`, and `--target-schema-version`.

Use `--dry-run` to review create, update, no-change, skip, or blocked actions without sending mutations. A missing resource can be created. Use `--overwrite` to create or update resources. Use `--update-existing-only` to update existing resources and skip missing ones. Direct updates remain blocked when Grafana reports Git Sync or file-provisioning ownership, and there is no ownership-bypass flag. Resource import does not delete, prune, or roll back dashboards.

Resource-v2 dry-run text, table, and JSON include the source path, API version, namespace, resource name, folder, ownership, blocker, and changed fields. Table output accepts `api_version`, `namespace`, `name`, `source_path`, `action`, `folder`, `ownership`, `blocker`, and `changed_fields` in `--output-columns`. With `--interactive` and a TUI-enabled build, the same review evidence is searchable and scrollable; create/update resources are written only after explicit confirmation. Interactive mode requires stdin and stdout TTYs.

JSON dry-run output is one versioned document with `kind`, `mode`, `dashboards`, and action `summary` fields. Combined-root index paths and standalone discovery must remain inside the selected input root; symbolic links are rejected. Grafana-added v2 schema defaults are normalized for comparison so replaying an unchanged source reports `no_change` instead of a false update.

Live resource-v2 apply is sequential and stops at the first failed write. Its error reports completed, failed, and not-attempted resource identities, preserves the original HTTP status, and explicitly states that no rollback was attempted.

## Failure checks
- if folder or org placement looks wrong, verify the routing flags before re-running live import
- if the replay looks too destructive, stop at `--dry-run` and inspect the export tree first
- if Grafana reports a provisioned or Git Sync-managed dashboard at the target UID, do not retry with a direct import; update the owning source and redeploy through that lane
- if the schema check blocks replay, confirm whether the source tree needs normalization before import
- if resource-v2 reports that the API is unavailable, verify Grafana serves the v2 `/apis` endpoint; do not retry the same resource through classic import
- if resource-v2 selects the wrong namespace, pass `--resource-namespace` explicitly and review the dry-run; source `metadata.namespace` is not authoritative

## Examples
```bash
# Preview updates and inspect preview.json before running the next command.
grafana-util dashboard import ./dashboards --profile dev --overwrite --dry-run --backup-dir ./before --json > preview.json
```

```bash
# Write only if the reviewed fingerprint still matches.
grafana-util dashboard import ./dashboards --profile dev --overwrite --backup-dir ./before --if-match @preview.json
```

```bash
# Dry-run import from the latest profile artifact workspace dashboard run.
grafana-util dashboard import --profile prod --local --table
```

```bash
# Let the importer select resource-v2 when its Grafana 12+/13 collection endpoint is available.
grafana-util dashboard import ./dashboards --profile prod --table
```

```bash
# Preview dashboard replacements.
grafana-util dashboard import ./dashboards --profile prod --overwrite --dry-run
```

```bash
# Force one expert lane when auto detection is not desired.
grafana-util dashboard import ./dashboards/resource-v2 --profile prod --input-format resource-v2 --resource-namespace default --table
```

## Related commands
- [dashboard export](./dashboard-export.md)
- [dashboard convert raw-to-prompt](./dashboard-convert-raw-to-prompt.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard publish](./dashboard-publish.md)
