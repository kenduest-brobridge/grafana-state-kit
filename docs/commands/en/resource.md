# `grafana-util status resource`

## Purpose
Run generic read-only Grafana resource queries through the `status` namespace.

## When to use
Use this when you need a read-only live lookup before a richer workflow exists in `dashboard`, `alert`, `datasource`, `access`, or `workspace`.

## Description
This namespace is intentionally narrower and more generic than the main operator workflows. It exists so you can inspect a supported live Grafana resource kind without waiting for a full domain-specific command surface. Treat it as a read-only utility surface, not as the primary entrypoint for day-to-day mutation work.

## Workflow
- Start with `status resource describe` to see the supported selector patterns and endpoint shape for each kind.
- Use `status resource kinds` to see the currently supported live resource kinds.
- Use `status resource list <kind>` when you need inventory for one kind.
- Use `status resource get <kind>/<identity>` to inspect one item. Available fields depend on its kind.

## Export and compare inventories offline
Use a non-secret `--source-id` for one instance, organization and read scope. Choose a different alias if any of them changes. The CLI compares the alias, namespace and resource kind. It cannot verify the alias against the server offline. Choose a new output path for each read.

```bash
# Save a variable summary for dev.
grafana-util status resource summary variables --profile dev --source-id dev --output-file variables.json
# Save the baseline variable snapshot.
grafana-util status resource export variables --profile lab --source-id lab-org1 --output-file before.json
# Capture the same scope again for comparison.
grafana-util status resource export variables --profile lab --source-id lab-org1 --output-file after.json
# Compare two local resource snapshots.
grafana-util status resource diff --before before.json --after after.json
# Export recording rules from lab.
grafana-util status resource export recording-rules --api-mode v1beta1 --profile lab --source-id lab-org1 --output-file rules.json
```

Only `variables` (auto or v2), `app-alert-rules`, `recording-rules` and `rule-sequences` (explicit v1beta1) support export. Files are redacted and cannot be imported. They retain names, UIDs, folder, resource version and a summary of variable type, rule pause state and expression count, or sequence member counts. Review identifiers before sharing. Queries, arbitrary labels, annotations and connection credentials are excluded.

Failed API reads exit nonzero and save a status record without partial items. A denied read yields `unauthorized`. Other read failures yield `unknown`. Fix the problem and retry with a new filename. The offline diff prints JSON. A successful comparison exits 0 for `changed` or `unchanged` and compares visible inventory and revisions only. A missing name is `unknown` unless you pass `--full-visibility` to confirm both reads covered every resource, in which case it is listed under `deleted`. Incomplete comparisons, invalid files and scope mismatches exit nonzero.

## Supported kinds
- `dashboards`
- `folders`
- `datasources`
- `alert-rules`
- `orgs`
- `playlists` (stable v1, read-only)
- `variables` (global variables, stable v2, identity metadata only)
- `app-alert-rules`, `recording-rules`, `rule-sequences` (identity metadata only, require `--api-mode v1beta1`). The existing `alert-rules` selector uses the provisioning API.
- `receivers`, `routing-trees`, `template-groups`, `time-intervals`, `inhibition-rules`
- `secure-values` (metadata only; `spec.value` is stripped defensively)

## Output
- `kinds` supports `text`, `table`, `json`, and `yaml`
- `list` supports `text`, `table`, `json`, and `yaml`
- `get` supports `text`, `table`, `json`, and `yaml`
- `--api-mode` accepts `auto`, `legacy`, `v1`, `v2`, and `v1beta1`.
- Dashboard `auto` tries App Platform v2, then v1, then classic endpoints. Folder `auto` tries v1 before classic. Only a collection's first-page 404 allows fallback. After an item 404, the CLI checks the same collection with `limit=1`. A readable collection preserves the item error. A failed later page means the list is incomplete. Prefer datasource UIDs because Grafana can disable numeric ID lookup.
- Notification and secure-value resources are public preview and require explicit `--api-mode v1beta1`; they are never auto-probed.
- `--namespace` selects the App Platform namespace and defaults to `default`.
- Playlist `auto` and `v1` read `playlist.grafana.app/v1` with continuation-token
  pagination and strict resource identity checks. Other API modes are rejected;
  HTTP errors, including 404, are returned without probing deprecated APIs.

## Recommended mode
- Prefer default `auto` for stable dashboard/folder inspection. Use explicit `v1` or `v2` when a script requires one envelope, `legacy` for classic-only access, and `v1beta1` only for the documented preview resources.

## Examples
```bash
# Inspect rotation playlists without modifying them.
grafana-util status resource list playlists --profile prod --namespace default --output-format table
# Read the configuration of the ops rotation playlist.
grafana-util status resource get playlists/ops-rotation --profile prod --namespace default
# Show the supported API and selectors for playlists.
grafana-util status resource describe playlists
```

```bash
# Describe the supported live resource kinds and selector patterns.
grafana-util status resource describe
```

```bash
# Show the currently supported generic resource kinds.
grafana-util status resource kinds
```

```bash
# List live dashboard resources from a local Grafana.
grafana-util status resource list dashboards --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# Fetch one datasource payload as YAML.
grafana-util status resource get datasources/prom-main --profile prod --output-format yaml
```

```bash
# Force legacy compatibility mode when needed.
grafana-util status resource get datasources/10 --api-mode legacy
```

```bash
# Inspect Grafana 13 notification receivers through the explicit preview API.
grafana-util status resource list receivers --api-mode v1beta1 --namespace default --profile prod --output-format json
```

`secure-values` is intentionally read-only metadata inspection. The command has no export or mutation path and removes `spec.value` even if a hostile or nonconforming server sends it.

## Related commands
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource list](./resource-list.md)
- [resource get](./resource-get.md)
- [resource export](./resource-export.md)
- [resource diff](./resource-diff.md)
- [dashboard](./dashboard.md)
