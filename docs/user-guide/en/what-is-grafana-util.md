# What grafana-util is for

`grafana-util` is a Rust CLI for backing up, comparing, migrating, and restoring Grafana **12.0+** resources. Start with direct commands (`dashboard`, `datasource`, `alert`, `access`) using a [config profile](../../commands/en/profile.md) or direct credentials; [workspace](../../commands/en/workspace.md) is optional for multi-resource batches.

**Check your version before writing.** The installer tracks published **v0.14.0**; this checkout describes unreleased **v0.15.0** behavior. Run `grafana-util --version` and `grafana-util dashboard import --help` to confirm flags on your binary.

## Who It Is For

Engineers who back up Grafana, move dashboards or datasources across environments or orgs, share single dashboards, or recover from bad overwrites without hand-editing JSON or curl scripts.

## Before / After

| Task | Manual UI or ad hoc scripts | With `grafana-util` |
| :--- | :--- | :--- |
| Back up dashboards | Download JSON files one by one; track folders separately. | [Export dashboards](../../commands/en/dashboard-export.md) with `index.json`, `folders.json`, optional `--include-history`, and `--all-orgs`. |
| Move across environments | Hand-edit datasource UIDs in panel JSON. | Remap fixed UIDs in memory with `--map-datasource OLD=NEW` on [dashboard diff](../../commands/en/dashboard-diff.md) and [dashboard import](../../commands/en/dashboard-import.md). |
| Keep folder placement | Recreate folders manually or land in General. | Keep the Classic tree intact and pass `--ensure-folders` (or `--import-folder-uid`) on [dashboard import](../../commands/en/dashboard-import.md). |
| Handle datasource secrets | Risk committing secrets or losing masked fields. | [Export datasources](../../commands/en/datasource-export.md) with masked placeholders; supply secrets separately on [datasource import](../../commands/en/datasource-import.md). |
| Undo dashboard overwrites | Hunt for old copies and diff JSON by hand. | `dashboard import` saves replaced dashboards to `before-*`; preview recovery with [dashboard restore](../../commands/en/dashboard-restore.md) or copy a past version forward with [dashboard history](../../commands/en/dashboard-history.md). |
| Reuse auth settings | Paste URLs and tokens into shell history. | Save defaults in [config profile](../../commands/en/profile.md) (`--token-env`, `--password-env`, `encrypted-file`, or `os`). |

## Core tasks and direct commands

Pick the resource command that fits your task; single-resource work needs no workspace.

| Area | Commands | Practical use |
| :--- | :--- | :--- |
| Connection & checks | [`config profile`](../../commands/en/profile.md), [`status`](../../commands/en/status.md) (`live`, `overview live`, `capabilities`) | Save auth defaults, check `/api/health`, inspect live domains, or probe Classic/v1/v2 APIs. |
| Dashboards | [`dashboard`](../../commands/en/dashboard.md) (`browse`, `list`, `export`, `diff`, `import`, `restore`, `history`, `dependencies`) | Back up, share one file (`share/`), diff, remap datasources, restore backups, or inspect history. |
| Datasources | [`datasource`](../../commands/en/datasource.md) (`list`, `types`, `export`, `diff`, `import`, `plan`, `add`, `modify`) | Inventory, export masked `datasources.json`, supply secrets on import, and diff across orgs. |
| Alerts | [`alert`](../../commands/en/alert.md) (`export`, `diff`, `import`, `restore`, `plan`, `apply`) | Export, diff, and restore rules, contact points, mute timings, templates, and policy trees. |
| Access | [`access`](../../commands/en/access.md) (`browse`, `user`, `team`, `org`, `service-account`) | Inventory, diff, and import organizations, users, teams and service accounts. Create or delete service account tokens separately. |
| Multi-resource batch | [`workspace`](../../commands/en/workspace.md) (`preview`, `apply`, optional `scan`, `test`, `package`, `ci`) | Optional combined batch preview and live apply across dashboards, alerts, and datasources. |

## Practical workflow example

These v0.15.0 examples assume profiles named `dev` and `stage`. The preview does not create a backup. Run the last example only if you already have a backup, replacing `./before` with its actual path.

```bash
# Back up dashboards from dev into a fresh directory.
grafana-util dashboard export --profile dev --output-dir ./dashboards
# Compare Classic raw dashboards against stage with a fixed datasource mapping.
grafana-util dashboard diff ./dashboards/raw --profile stage --map-datasource prom-dev=prom-stage --ignore-version
# Preview folder placement and replacements in stage.
grafana-util dashboard import ./dashboards/raw --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --overwrite --dry-run
# Preview restoring existing dashboards from a pre-overwrite backup.
grafana-util dashboard restore ./before --profile stage
```

- **Folders & mapping**: keep `raw/`, `index.json`, and `folders.json` together (`--ensure-folders` avoids General; `--import-folder-uid` targets one folder). `--map-datasource OLD=NEW` remaps fixed UIDs once in memory without changing variables (`$ds`, `[[ds]]`, `${source}`) or backup files (not with `--use-export-org`).
- **Single-dashboard sharing**: `dashboard export --dashboard-uid <UID> --model classic|v2` writes under `share/`; add `--share-externally` for Grafana UI datasource selection.

## Previews, write consequences, and release differences

The table covers dashboard import and restore. Check the command reference for other resource types.

| Action | Published v0.14.0 | Unreleased checkout (planned for v0.15.0) |
| :--- | :--- | :--- |
| Preview import | Always pass `--dry-run` | Previews by default |
| Create missing items only | Omit `--dry-run` | Pass `--yes` after preview |
| Preview replacements | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| Write creates and updates | `--replace-existing` | `--overwrite` writes immediately without `--yes` |
| Restore existing dashboards | Preview an import from the backup | `grafana-util dashboard restore ./before --profile dev` (add `--yes` to write) |

Key rules on unreleased **v0.15.0**:

- **`--overwrite` writes immediately** on resource imports unless `--dry-run` is also passed. Creating orgs (`--create-missing-orgs`) and removing team memberships (`access team` / `access user`) still require `--yes`; alert overwrites/restores also require `--if-match @preview.json`.
- **Pre-write `before-*` backup & restore**: when `dashboard import` replaces existing dashboards (including `dashboard restore`), it saves matching live dashboards to a private `before-*` directory beside the input (or `--backup-dir NEW`) before the first write. Local `dashboard restore` updates existing dashboards only and skips missing UIDs (recreate deleted ones with `dashboard import --missing-only`); live `dashboard history restore` creates a new latest revision. Neither restores permissions.
- **Source-owned targets**: Git Sync and file-provisioned dashboards (and read-only provisioned datasources) are blocked from direct API overwrites; edit their owning source instead.

## What it is not for

- One quick edit or lookup in the Grafana UI.
- Dashboards managed by Grafana Git Sync or file provisioning (edit the source repository instead).

## What success looks like

- You can run a direct read, backup, or diff without setting up a workspace.
- You verified whether your binary is **v0.14.0** or unreleased **v0.15.0** before using write flags.
- You preview changes, verify folder/datasource handling, and know how to recover before overwriting live state.

## Failure checks

- Flags differ from examples: run `grafana-util --version` and `grafana-util dashboard import --help`.
- Missing dashboards or orgs: check your profile, active org scope, and whether Basic auth is needed (especially for `--all-orgs`).
- Blocked by provisioning or Git Sync: update the source repository or provisioning files instead of retrying API import.
- Need exact flags or recovery steps: see [Troubleshooting](troubleshooting.md) or the [Command Reference](../../commands/en/index.md).

## Next steps

- [Getting Started](getting-started.md) — install, configure a profile, and run first checks
- [Architecture & Design Principles](architecture.md) — read/write boundaries, export formats, and raw/v2 routing
- [New User Path](role-new-user.md) — auth choices and safe first commands
- [Best Practices & Recipes](recipes.md) — environment migration and interrupted-import recovery
- [Command Reference](../../commands/en/index.md) — per-command flags and examples

---
[⬅️ Back to handbook home](index.md) | [➡️ Next: Getting Started](getting-started.md)
