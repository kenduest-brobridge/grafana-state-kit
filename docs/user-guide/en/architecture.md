# Architecture & Design Principles

## Who It Is For

Engineers backing up Grafana, moving dashboards or datasources across environments or orgs, or verifying Classic `raw/` vs native `resource-v2/` routing.

## Primary Goals

Pick the right export format, preserve folders and datasource mappings, and know what writes before running it. Everyday work uses direct commands with a [config profile](../../commands/en/profile.md) or credentials; [workspace](../../commands/en/workspace.md) is optional for multi-resource batches.

## Before / After

Before writing, record UIDs, folders, orgs, and fixed datasource UIDs, then check `grafana-util --version` and `grafana-util dashboard import --help` (published **v0.14.0** always requires `--dry-run` to preview; unreleased **v0.15.0** previews imports by default). After writing, diff against the backup or repeat the preview to verify `no_change`.

## What reads and what writes

Rules below apply to unreleased **v0.15.0** (on **v0.14.0**, always pass `--dry-run` to preview). Not all commands preview or create backups; check each command reference before writing.

| Task | Command | Effect |
| :--- | :--- | :--- |
| Check & inspect | [`config profile`](../../commands/en/profile.md) `validate --live`, [`status`](../../commands/en/status.md) `capabilities`, `live`, `staged` | Read-only (`/api/health`, `limit=1` probes, live/local reads). Does not prove write permission. |
| Export & compare | [`dashboard export`](../../commands/en/dashboard-export.md), [`dashboard diff`](../../commands/en/dashboard-diff.md) | `export` writes local files only. `diff` is read-only (exit `0` equal, `1` changed/missing, `2` error). |
| Import dashboards | [`dashboard import`](../../commands/en/dashboard-import.md) | Previews by default; `--yes` creates missing dashboards. `--overwrite` writes immediately (preview with `--overwrite --dry-run`). |
| Restore dashboards | [`dashboard restore`](../../commands/en/dashboard-restore.md), [`dashboard history`](../../commands/en/dashboard-history.md) | Local backup `restore` updates existing dashboards only and skips missing UIDs (recreate deleted ones with `dashboard import --missing-only`). Live `history restore` copies a past version as a **new latest revision** (old version stays in history). |
| Other domains | [`datasource import`](../../commands/en/datasource-import.md), [`alert import`](../../commands/en/alert-import.md), [`alert restore`](../../commands/en/alert-restore.md), [`access`](../../commands/en/access.md), [`workspace`](../../commands/en/workspace.md) | Resource imports preview by default; `--overwrite` writes immediately (alert overwrites/restores also require `--if-match`). `workspace apply --live` writes a saved plan. |

When `dashboard import` replaces existing dashboards (including `dashboard restore`), it saves matching live dashboards to a private `before-*` directory beside the input (or `--backup-dir NEW`) and verifies readback before the first write. Previews create no backup; check other command references for their recovery rules.

## Which file goes where

- **Classic backups (`raw/`, `index.json`, `folders.json`)**: keep together; folder paths live outside dashboard JSON. Add `--ensure-folders` when creating from a nonempty folder inventory (or `--import-folder-uid` to override). Permissions are exported as separate evidence and are never applied by import or restore.
- **Sharing & provisioning**: `prompt/` is for Grafana UI upload, `share/` (`--share-externally`) is for single-dashboard sharing, and `provisioning/` is for file provisioning. CLI import rejects `prompt/` and unresolved external markers.
- **Datasource mapping & secrets**: `--map-datasource OLD=NEW` remaps fixed UIDs once in memory on `dashboard diff` and `dashboard import` (Classic or v2), keeping queries, variables (`$ds`, `[[ds]]`, `${source}`), and backups intact (not with `--use-export-org`). Datasource `datasources.json` masks secrets; pass withheld values on [datasource import](../../commands/en/datasource-import.md).
- **Native exports**. `--native` includes the stable formats the server offers. Keep `resource-v1/` for archival use. Use `resource-v2/` for native imports.
- **Mixed backups**. In auto mode, Classic-only options such as `--ensure-folders` select `raw/`. Otherwise, when v2 files are present, the CLI checks the target v2 collection. If the source contains multiple namespaces, specify `--resource-namespace`. See [format selection](../../commands/en/dashboard-import.md).
- **Exact 404 fallback**: **only HTTP `404` on that collection probe** falls back to the combined backup's Classic `raw` copy (`fallback=used`). `401`/`403`, `5xx`, network, and malformed responses stop immediately; v2-only inputs, explicit `--input-format resource-v2`, and `dashboard restore --resource-namespace` never fall back. Full routing and mapping examples live in [dashboard import](../../commands/en/dashboard-import.md) and [dashboard diff](../../commands/en/dashboard-diff.md).

```bash
# Check Classic, v1, and v2 dashboard API availability.
grafana-util status capabilities --profile prod --namespace default --output-format json
# Preview replacements on v0.15.0. Save the preview outside the backup.
grafana-util dashboard import ./dashboards --profile stage --overwrite --dry-run --backup-dir ./before --json > preview.json
```

## What success looks like

- `selected=` on stderr matches the intended Classic or `resource-v2` lane before writing.
- Target UIDs, folders, orgs, and datasources match; repeating the preview shows `no_change` (`dashboard diff --ignore-version` exits `0`).

## Failure checks

- **Preview is not a lock**: it cannot reserve revisions or prove write permission. Save JSON previews outside the input directory and pass `--if-match @preview.json` to stop on drift.
- **Scope & ownership**: check org (`/api/org`), folder UID/path, plugins, library panels, and fixed datasource UIDs. Edit Git Sync or file-provisioned targets at their owning source.
- **Interrupted writes & sensitive data**: batch writes do not auto-rollback; check stderr counts, live state, and any `before-*` backup before retrying. Review exports for sensitive queries, URLs, or labels before sharing.

---
[⬅️ Previous: Automation and CI](role-automation-ci.md) | [🏠 Home](index.md) | [➡️ Next: Dashboard Management](dashboard.md)
