# `grafana-util status resource get`

## Purpose
Fetch one supported live Grafana resource by selector.

## When to use
Use this when you need the live payload for one supported resource item and want a simpler generic query than building a full export or inspect workflow.

## Key flags
- positional `SELECTOR`: required `<kind>/<identity>` selector, for example `dashboards/cpu-main` or `datasources/prom-main`
- `--profile`, `--url`, `--token`, `--basic-user`, `--basic-password`: live Grafana connection settings
- `--output-format`: choose `text`, `table`, `json`, or `yaml`
- `--api-mode`: `auto`, `legacy`, `v1`, `v2`, or explicit preview `v1beta1`
- `--namespace`: App Platform namespace, default `default`

## Notes
- Prefer the datasource UID. Numeric IDs with `--api-mode legacy` require Grafana's optional ID route. Grafana 13.4.1 returned 404 for that route in the OSS lab even when the UID lookup succeeded.
- Selector kinds include stable resources plus the Grafana 13 preview notification and `secure-values` kinds listed by `status resource kinds`.
- `secure-values` never returns secret material through this command; `spec.value` is stripped before text, table, JSON, or YAML rendering.
- `text` and `table` summarize the object. Use `json` or `yaml` for all fields available to that kind.

## Repository sync status

Use `grafana-util status resource get repositories/ops --api-mode v1beta1 --profile lab --output-format json` to read the repository’s reported `status.sync` and numeric timestamps directly. No job history is required. Known errors appear as fixed categories, others as `unknown`. Configuration, remote URLs and logs are omitted.

## Identity metadata

Use a name returned by the preferences list, for example `grafana-util status resource get preferences/user-example --profile lab`. All formats omit preference settings, annotations and owner details outside the object name. Names can identify owners. Snapshot export and workspace import are unavailable for this kind.

On Grafana 13.4.1, `variables` and the three App Platform rule kinds return identity metadata in every format. They exclude queries, `spec`, status and arbitrary annotations. Use `metadata.name` as the identity. Grafana 12.0.10 and 12.4.18 returned 404 for these paths.

## Examples
```bash
# Read the region variable by name.
grafana-util status resource get variables/region --profile lab --api-mode v2 --output-format json
# Inspect the cpu-high rule.
grafana-util status resource get app-alert-rules/cpu-high --profile lab --api-mode v1beta1 --output-format json
```

```bash
# Fetch one live dashboard by UID.
grafana-util status resource get dashboards/cpu-main --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# Fetch one datasource payload as YAML.
grafana-util status resource get datasources/prom-main --profile prod --output-format yaml
```

```bash
# Fetch one org payload by numeric ID.
grafana-util status resource get orgs/1 --profile prod --output-format json
```

```bash
# Prefer the legacy datasource numeric-ID path.
grafana-util status resource get datasources/10 --api-mode legacy --url http://localhost:3000
```

## Related commands
- [resource](./resource.md)
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource list](./resource-list.md)
