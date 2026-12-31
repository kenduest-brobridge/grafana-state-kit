# dashboard export

## Purpose
Export dashboards to Git-friendly `raw/`, `prompt/`, and `provisioning/` files, with optional per-version `history/` artifacts.

An empty export records zero dashboards in the indexes and metadata. With `--all-orgs`, the summary includes empty organizations alongside populated ones. For Classic diff, select the organization's `raw/` directory (`classic/raw/` with `--native`). Use a fresh output directory if earlier dashboards or old organization directories remain.

Native collections served with zero items have an empty `objects/` directory and index. A resource-only export fails if none of the requested stable APIs are available. Keep the metadata and indexes with the backup.

Dashboard export prepares the entire batch in temporary files beside their destinations before replacing files. Allow enough space for the new export alongside the previous one. Overwrite refuses symbolic links, read-only files and Unix hard links. If a replacement fails, the CLI attempts to restore earlier files and reports any originals requiring manual recovery.

## When to use
Use this when you need a local export tree for later import, review, diff, Git review, or file-provisioning workflows. Add `--include-history` when you also need dashboard revision-history artifacts under each exported org scope. The `prompt/` lane is for Grafana UI import, not dashboard API import; use `dashboard convert raw-to-prompt` when you need to convert ordinary or raw dashboard JSON into prompt JSON.

## Export one dashboard for Grafana import
To replay one file with the CLI, keep datasource references and run `grafana-util dashboard import ./out/share/cpu.classic.json --profile lab --dry-run` after export. Native v2 works the same way on a compatible server. Use Grafana UI for external sharing files with unresolved inputs.

Use `--dashboard-uid` for one saved dashboard. Choose `--model classic` (default) or `--model v2`. Leave out `--share-externally` to keep datasource references. Add it to prepare datasource selection when importing in Grafana.

```bash
# Keep existing datasource references in Classic JSON.
grafana-util dashboard export --profile lab --dashboard-uid cpu --model classic --output-dir ./out
# Let the recipient choose datasources during v2 import.
grafana-util dashboard export --profile lab --dashboard-uid cpu --model v2 --share-externally --output-dir ./out
```

These examples write `out/share/cpu.classic.json` and `out/share/cpu.v2.external.json`. Use `--dry-run` to validate without writing. Replacing a file requires `--overwrite`. Keep these files separate from backup trees, run directories, history, provisioning and `--portable-v2`.

- Classic sharing builds `__inputs` and resets query selections. Use Classic on Grafana 12. An explicit v2 request requires the stable API and stops on a 404.
- V2 sharing uses Grafana query labels and keeps datasource variables and shared dashboard queries. Use the current org namespace. For library panels, use Classic or Grafana's own external export to inline the panels.
- Review files before distributing them. They can contain queries, constants, datasource display names and custom metadata. External export needs datasource read access.

## Before / After
- **Before**: export is a one-off action, and you only discover later whether the tree is reviewable or reusable.
- **After**: export becomes the first artifact in a repeatable workflow that can feed inspect, diff, dry-run import, and Git review.

## Key flags
- `--dashboard-uid`: export one saved dashboard to a JSON file under `share/`.
- `--model`: select `classic` or stable `v2` for a single dashboard. Grafana 12 users should use Classic.
- `--share-externally`: prepare datasource selection for a single dashboard. Review queries, constants and display names before sharing.
- `--output-dir`: target directory for the export tree.
- `--org-id`: export one explicit Grafana org.
- `--all-orgs`: export each visible org into per-org subdirectories. Prefer Basic auth.
- `--flat`: write files directly into each export variant directory.
- `--overwrite`: replace existing export files.
- `--without-raw`, `--without-prompt`, `--without-provisioning`: skip a variant.
- `--include-history`: write per-version dashboard revision-history artifacts under `history/<uid>/vN.history.json` for each exported org scope.
- `--native`: shortcut for `--resource-format all`; add every stable native dashboard resource lane served by the target. It is mutually exclusive with an explicit `--resource-format`.
- `--resource-format`: add native App Platform resource lanes: `none` (default), `v1`, `v2`, or `all`.
- `--portable-v2`: remove known server metadata from the native v2 lane. Requires `--resource-format v2|all` or `--native`, and a served v2 API. Other lanes retain their normal output.
- `--resource-namespace`: override the App Platform namespace for resource export. It is required for resource-only export; mixed exports default to `default` for Grafana OSS org 1 and `org-<id>` for other orgs.
- `--provider-name`, `--provider-org-id`, `--provider-path`: customize the generated provisioning provider file.
- `--provider-disable-deletion`, `--provider-allow-ui-updates`, `--provider-update-interval-seconds`: tune provisioning behavior.
- `--run`: write under an artifact workspace run when `--output-dir` is omitted. Use `timestamp` for a new timestamped run or `latest` to reuse the latest recorded run.
- `--run-id`: write under one explicit artifact workspace run id when `--output-dir` is omitted.
- `--dry-run` checks destination conflicts without writing. Available space and write permissions can still prevent an actual export.

## Notes
- Use a fresh directory for a complete backup. History cleanup participates in the same batch. Power loss or forced termination during replacement can leave mixed revisions. Keep the last verified backup and retry in a new directory.
- A dashboard with UID `index` is saved as `dashboard~index.json` to keep `index.json` available for the inventory. The UID inside the file stays unchanged.
- If two UIDs produce the same export path, export those dashboards separately into different directories. `--overwrite` cannot resolve this conflict.
- Writes `raw/`, `prompt/`, and `provisioning/` by default.
- Resource-enabled exports use a family layout: classic lanes move under `classic/`, while native envelopes are written under `resource-v1/objects/` and/or `resource-v2/objects/`. Native envelopes are archived unchanged by default.
- `--portable-v2` preserves the entire v2 `spec`, resource name, source namespace, folder annotation, custom labels/annotations, and ownership metadata. It removes only `status`, known server ObjectMeta fields (`uid`, `resourceVersion`, `generation`, `creationTimestamp`, `deletionTimestamp`, `deletionGracePeriodSeconds`, `managedFields`, `selfLink`), the `grafana.app/deprecatedInternalID` label, and the three server annotations `grafana.app/createdBy`, `grafana.app/updatedBy`, and `grafana.app/updatedTimestamp`. Unknown metadata remains intact.
- Portable v2 export requires each resource to identify a stable v2 Dashboard and match the requested namespace. During resource-v2 import, `--resource-namespace` selects the destination namespace; the source namespace retained in the artifact is not a destination override. Use import's `--folder-uid` when the source folder UID is not valid at the destination. Ownership metadata remains visible; portable export does not bypass managed-destination import guards.
- The default export remains Classic-only and keeps the existing `raw/`, `prompt/`, and `provisioning/` behavior. Use `--native` when the next step is an auto-routed import that may prefer resource-v2.
- Before writing a resource lane, the exporter probes its collection endpoint. Explicit `v1` or `v2` requests fail if that version returns 404; `all` keeps every served lane and skips only versions that return 404. Authorization and server errors are never treated as unsupported.
- Resource artifacts are for `/apis/dashboard.grafana.app/...`, not Grafana UI import. In particular, v2 `spec.elements` is preserved and is not rewritten as classic `panels`.
- A resource-only export (`--without-raw --without-prompt --without-provisioning --resource-format v1|v2|all`) requires `--resource-namespace`, then lists and writes the served App Platform collection directly without legacy dashboard, folder, datasource, or org API permissions.
- Resource-only export does not support `--all-orgs`; run one export for each explicit App Platform namespace.
- Grafana Cloud resource endpoints use stack namespaces such as `stacks-123`; pass that value with `--resource-namespace stacks-123`.
- Use Basic auth with `--all-orgs`.
- Non-flat `raw/` and `prompt/` exports mirror Grafana folder paths, for example `Platform / Team / Infra` becomes `raw/Platform/Team/Infra/`.
- Dashboard JSON filenames use stable dashboard UIDs, for example `raw/Platform/Team/Infra/cpu-main.json`, so title edits change content without renaming files.
- Export indexes record each dashboard's `folderUid`, `folderTitle`, and full `folderPath`, so later repair, review, and conversion workflows do not depend on dashboard JSON carrying `meta.folderUid`.
- Older exports with leaf-folder-only `raw/` or `prompt/` layouts can be repaired with `dashboard convert export-layout`.
- Use `--flat` for files directly under each variant directory.
- Use `--include-history` to add per-version `history/<uid>/vN.history.json` files under each exported org scope.
- The provider file is `provisioning/provisioning/dashboards.yaml`.
- Keep `raw/` for API import or diff, `prompt/` for UI import, and `provisioning/` for file provisioning.
- For Grafana Git Sync targets, treat the Git repository as the deployment source. Use export output for evidence, review, or migration, then update the repo/PR path instead of replaying the dashboard through direct API import.

## Artifact workspace output

When `--output-dir` is omitted, `dashboard export` writes to the artifact workspace from the selected profile config. The default config file is `grafana-util.yaml` in the current directory, overrideable with the root `--config <file>` flag or `GRAFANA_UTIL_CONFIG`.

If the config does not set `artifact_root`, the default is `.grafana-util/artifacts` next to the config file. Relative `artifact_root` values are also resolved from the config file directory.

The run layout is:

```text
<artifact_root>/<profile-or-default>/runs/<run-id>/dashboards/
<artifact_root>/<profile-or-default>/latest-run.json
```

Use `--run timestamp` for a fresh export run, `--run-id <name>` for a deterministic run id, and `--run latest` mainly for local read commands that should consume the latest successful run.

## Export lane differences

`dashboard export` writes three dashboard representations by default. That is not just extra output; it separates three different Grafana entrypoints before the next person has to guess whether one JSON file is safe to import, review, or mount into provisioning.

Think of `raw/` as the field negative. It is closest to what the API returned and is the lane you keep when the export needs to be traceable, reviewable, repeatable, and fit for Git history. Start here for backup, diff, review, dry-run import, and `dashboard import`.

Think of `prompt/` as the handoff copy for a person using the Grafana UI. It is shaped for the Import dashboard flow in the browser, not for automated API replay. If you only have ordinary dashboard JSON or a `raw/` file, convert it with `dashboard convert raw-to-prompt` before handing it to a UI user.

Think of `provisioning/` as the deployment projection Grafana reads from disk. It includes dashboard JSON plus provider YAML, and it belongs in Grafana provisioning paths for startup or provisioning reload. It is not an interactive import path, and it should not replace `raw/` as the main review or replay source.

| Lane | Contents | Best next step | Notes |
| :--- | :--- | :--- | :--- |
| `raw/` | Dashboard JSON read from the Grafana API with the context needed for API import. | `dashboard import`, `dashboard diff`, `dashboard review`, `dashboard dependencies`, `workspace scan/test/preview`. | This is the best format for CLI replay, diff, review, and Git history. If you are not sure which lane to keep, keep `raw/`. |
| `prompt/` | Dashboard JSON shaped for Grafana UI import prompts. | Human handoff, Grafana UI Import dashboard flow, or converting ordinary dashboard JSON into a UI-importable shape. | Do not use this as the input for API replay through `dashboard import`. Use `dashboard convert raw-to-prompt` when you only have ordinary or raw dashboard JSON. |
| `provisioning/` | File provisioning tree with dashboard JSON plus provider YAML. | Mount into Grafana provisioning paths or keep as a GitOps-style file-provisioning source. | The provider YAML defaults to `provisioning/provisioning/dashboards.yaml`. This lane is for Grafana provisioning reload/startup, not interactive API import. |
| `resource-v1/`, `resource-v2/` | Native App Platform dashboard resource envelopes. | API evidence, resource-aware review, and Git-managed workflows. | Enabled with `--resource-format`; not compatible with the Grafana UI import prompt. |

Common choices:

- For backup, review, diff, or dry-run import, start from `raw/`.
- For a human UI import handoff, deliver `prompt/`.
- For Grafana file provisioning, use `provisioning/` and confirm the provider settings match the deployment path.
- For Git Sync-owned folders, keep the dashboard JSON in the Git Sync repository and let Grafana sync from that source; do not use export output as a shortcut around the PR/provisioning workflow.
- If you only need one output shape, use `--without-raw`, `--without-prompt`, or `--without-provisioning` to reduce noise.

## What success looks like
- a `raw/` tree exists for API replay and deeper inspection
- a `prompt/` tree exists when you need a cleaner handoff for UI-style import
- a per-version `history/<uid>/vN.history.json` tree exists under each exported org scope when you pass `--include-history`
- the export tree is stable enough to commit, diff, or inspect before mutation

## Failure checks
- if dashboards are missing, check org scope before suspecting the exporter
- if multi-org output looks partial, check whether the credential can really see every org
- if expected history artifacts are missing, confirm that you passed `--include-history` and are checking the right org scope
- if the next step is import, confirm whether you should continue from `raw/` or `prompt/`

## Examples
```bash
# Export dashboards to `raw/`, `prompt/`, and `provisioning/` files.
grafana-util dashboard export --profile prod --output-dir ./dashboards --overwrite
```

```bash
# Export dashboards to `raw/`, `prompt/`, and `provisioning/` files.
grafana-util dashboard export --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --output-dir ./dashboards --overwrite
```

```bash
# Export dashboards to `raw/`, `prompt/`, and `provisioning/` files.
grafana-util dashboard export --url http://localhost:3000 --basic-user admin --prompt-password --all-orgs --output-dir ./dashboards --overwrite
```

```bash
# Export dashboards plus per-org revision-history artifacts into a reusable tree.
grafana-util dashboard export --url http://localhost:3000 --basic-user admin --prompt-password --all-orgs --include-history --output-dir ./dashboards --overwrite
```

```bash
# Export dashboards into the profile artifact workspace with a timestamped run id.
grafana-util dashboard export --profile prod --run timestamp --overwrite
```

```bash
# Export every stable dashboard resource API version served by Grafana 12+/13.
grafana-util dashboard export --profile prod --native --output-dir ./dashboards --overwrite
```

```bash
# Export only Grafana Cloud App Platform v2 resources with a resource-scoped token.
grafana-util dashboard export --profile prod --without-raw --without-prompt --without-provisioning --resource-format v2 --resource-namespace stacks-123 --output-dir ./dashboards --overwrite
```

```bash
# Prepare native v2 artifacts for migration while retaining their spec and ownership.
grafana-util dashboard export --profile prod --resource-format v2 --portable-v2 --output-dir ./dashboards --overwrite
```

## Related commands

- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard import](./dashboard-import.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard convert raw-to-prompt](./dashboard-convert-raw-to-prompt.md)
- [dashboard convert export-layout](./dashboard-convert-export-layout.md)
- [dashboard history](./dashboard-history.md)
