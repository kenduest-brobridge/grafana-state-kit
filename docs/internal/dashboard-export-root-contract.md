# Dashboard Export-Root Contract

Detailed requirements for the current dashboard staged export contract.

## Summary

- The dashboard export root is a typed contract boundary.
- `raw/` is the canonical staged export variant for dashboard consumers.
- `provisioning/` is a derived provisioning-oriented variant with its own
  explicit input contract; compare it against Grafana file provisioning later
  rather than treating it as the source of truth.
- Combined roots are valid only for commands that explicitly consume the
  dashboard export-root contract.

## Stable Root Contract

- Stable root-manifest fields:
  `schemaVersion`, `toolVersion`, `kind`, `variant`, `scopeKind`,
  `dashboardCount`, `indexFile`, `format`, `foldersFile`, `datasourcesFile`,
  `permissionsFile`, `org`, `orgId`, `orgCount`, `orgs`
- Stable root scope kinds:
  `org-root`, `all-orgs-root`, `workspace-root`
- Scope semantics:
  - `org-root`: one dashboard export scope with one export identity
  - `all-orgs-root`: aggregate dashboard export root that still owns dashboard
    export metadata directly
  - `workspace-root`: higher-level staged workspace that contains the dashboard
    export tree and sibling staged domains such as `datasources/`

## Boundary Notes

- Dashboard permissions belong with access evidence and access workflows, not
  as embedded dashboard JSON fields.
- `permissionsFile` is export-root metadata for the staged tree; it does not
  turn permissions into part of the dashboard JSON contract.
- Native exports add `resource-v1/` or `resource-v2/` to the backup tree.
  Import inventories indexed variants in `dashboard/import/auto.rs`. With
  raw and v2 present, auto mode probes the v2 collection unless a Classic-only
  option selects raw. Only a collection 404 permits fallback after that probe.
  Explicit v2 and v2-only inputs never convert to Classic. Native v1 is archival.
- Single-dashboard `--dashboard-uid` writes a separate `share/` file through
  `dashboard/export_share.rs`. External sharing prepares datasource selection.
  Import and Classic diff apply explicit `--map-datasource` mappings in memory.
  Without mappings, diff compares the original files.

## Output-Layering Rule

- `dashboard summary --input-dir ...` output keeps `text`, `table`, and `csv`
  as operator-summary views.
- Summary `json` and `yaml` remain the machine-readable full summary contract.
- Specialized report outputs such as governance and dependency reports stay
  report-specific and are not part of the baseline summary-layer contract.

## Compatibility Rule

- Additive evolution is allowed when older readers can ignore new fields
  without changing the meaning of existing fields.
- `schemaVersion` should bump only for real breaking changes to the dashboard
  root-manifest or staged input semantics.

## Native-v2 Portable Export

`dashboard export --portable-v2` is opt-in and requires a served resource-v2
lane. Archival export is unchanged by default; classic and v1 artifacts are
unaffected. The transform preserves the complete opaque `spec`, resource
name/namespace, folder annotations, ownership and unknown metadata.

Remove only these verified source/server fields:

- ObjectMeta: `uid`, `resourceVersion`, `generation`, `creationTimestamp`,
  `deletionTimestamp`, `deletionGracePeriodSeconds`, `managedFields`, `selfLink`.
- Annotations: `grafana.app/createdBy`, `grafana.app/updatedBy`,
  `grafana.app/updatedTimestamp`.
- Label: `grafana.app/deprecatedInternalID`; top-level `status`.

This is metadata portability, not datasource, folder or ownership migration.
Import still validates the explicit namespace and retains managed-resource
guards and destination resource-version handling. Policy evidence:
[Kubernetes ObjectMeta](https://github.com/kubernetes/apimachinery/blob/v0.34.1/pkg/apis/meta/v1/types.go)
and [Grafana pull processing](https://github.com/grafana/gcx/blob/main/internal/resources/process/serverfields.go).


## Prompt Placeholder Boundary

- `prompt/` artifacts may contain both dashboard-variable references and
  external-import placeholders.
- Treat `$datasource` as a Grafana dashboard variable reference, not as a raw
  synonym for `${DS_*}`.
- Treat `${DS_*}` as an external-import input placeholder backed by
  `__inputs`.
- Migration logic must preserve the distinction when the original dashboard
  keeps a datasource-variable workflow alive inside panels or templating.
- Do not infer mixed datasource families solely from the presence of
  `$datasource`. That marker often means the dashboard is routing datasource
  selection through one variable rather than hard-coding one concrete
  datasource per panel.

## Documentation Guidance

- Keep the short summary in `docs/DEVELOPER.md`.
- Keep this file as the current detailed dashboard contract doc.
- Trace files should record changes to this contract, not restate the whole
  contract.
- Future module splits should follow responsibility boundaries, not line-count
  thresholds. Keep large dashboard modules readable as facades over a stable
  workflow.
