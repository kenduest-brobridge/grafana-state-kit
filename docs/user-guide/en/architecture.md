# Architecture & Design Principles

## Who It Is For

Engineers backing up Grafana, sharing one dashboard or moving resources between organizations.

## Primary Goals

Choose the right export format and identify which command writes to Grafana. A single export or import can run directly with a connection profile.

## Before / After

Before a move, record the source UID, folder and datasource references. After import, compare the target with the backup or repeat the mapped preview.

## What reads and what writes

| Task | Command | Effect |
| --- | --- | --- |
| Check a connection | [config profile](../../commands/en/profile.md) validate with `--live` | Calls the health endpoint. Check resource permissions separately. |
| Inspect Grafana | [status](../../commands/en/status.md) live or overview live | Reads current state. Staged checks inspect local artifacts. |
| Move dashboards | [dashboard](../../commands/en/dashboard.md) export, diff, import | Export writes local files. Import previews by default. Use `--yes` to write while protecting existing UIDs. `--overwrite` writes immediately. Preview replacements with `--overwrite --dry-run`. |
| Move other resources | [datasource](datasource.md), [alert](alert.md), [access](access.md) | Use each resource's own import and preview options. A standalone alert rule can exist without a dashboard link. |
| Apply a batch | [workspace](../../commands/en/workspace.md) preview and apply | Save a plan with `--save-plan`. Only use `workspace apply --live PLAN` when ready to write. |

## Which file goes where

- Keep the Classic export tree together. The index and folder inventory carry placement information outside dashboard JSON. Use `raw/` for Classic comparison and replay. Permissions are separate evidence.
- Use `prompt/` for Grafana UI upload or export one dashboard to `share/`. Add `--share-externally` for datasource selection. Use `provisioning/` for file provisioning.
- Native `resource-v1/` and `resource-v2/` contain API objects. The native importer accepts v2. A combined raw and v2 backup normally selects v2 after a collection probe. A missing collection (404) permits Classic fallback when raw is present. A missing individual dashboard can mean create. Permission errors and server failures stop the probe.
- Explicit v2 selection requires that API. Classic-only options such as `--ensure-folders` select Classic in auto mode. See [dashboard import](../../commands/en/dashboard-import.md) for namespace and routing rules.

## What success looks like

The target UID and folder match the intended destination. Repeating the same Classic update preview reports `no_change` for unchanged dashboards.

## Failure checks

A preview cannot reserve a revision or prove write access. Check the organization, folder, UID and datasource references. For dashboards managed by file provisioning or Git Sync, change the owning source. After a partial failure, read back the interrupted item and preview again before retrying.

Datasource exports can contain placeholders instead of credentials. Supply missing values separately through [datasource import](../../commands/en/datasource-import.md). Inspect queries, URLs, labels and custom fields before sharing any export or committing it to Git.

---
[⬅️ Previous: Getting Started](getting-started.md) | [🏠 Home](index.md) | [➡️ Next: Dashboard Management](dashboard.md)
