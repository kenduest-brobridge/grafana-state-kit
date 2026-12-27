# `grafana-util status resource list`

## Purpose
List one supported live Grafana resource kind.

## When to use
Use this when you need a read-only live inventory for one supported resource kind but do not yet need a higher-level domain workflow.

## Key flags
- positional `KIND`: a stable kind or Grafana 13 preview kind listed by `status resource kinds`
- `--profile`, `--url`, `--token`, `--basic-user`, `--basic-password`: live Grafana connection settings
- `--output-format`: choose `text`, `table`, `json`, or `yaml`
- `--api-mode`: `auto`, `legacy`, `v1`, `v2`, or explicit preview `v1beta1`
- `--namespace`: App Platform namespace, default `default`

## Repository sync status

Use `grafana-util status resource list repositories --api-mode v1beta1 --profile lab` for reported sync states and finish times. The endpoint responded on Grafana 13.4.1 and returned 404 on 12.0.0 and 12.4.18. An empty list or `unknown` cannot confirm success.

## Identity metadata

Preferences v1 was verified on Grafana 13.4.1. Grafana 12.0.0, 12.0.10 and 12.4.18 returned 404 for this endpoint after startup.

Use `grafana-util status resource list preferences --profile lab` to see the preference objects visible to the caller. The v1 API returns a caller-specific view. This command shows names, namespaces and resource versions. Names can identify users or teams. Keep them out of public logs. The CLI does not fall back to v1alpha1.

On Grafana 13.4.1, `variables` and the three App Platform rule kinds return identity metadata in every format. They exclude queries, `spec`, status and arbitrary annotations. Use `metadata.name` as the identity. Grafana 12.0.10 and 12.4.18 returned 404 for these paths.

## Examples
```bash
# List v2 variables in lab.
grafana-util status resource list variables --profile lab --api-mode v2 --output-format json
# List app alert rules through the preview API.
grafana-util status resource list app-alert-rules --profile lab --api-mode v1beta1 --output-format json
```

```bash
# List dashboards as a table from a local Grafana.
grafana-util status resource list dashboards --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# List folders as YAML.
grafana-util status resource list folders --profile prod --output-format yaml
```

```bash
# List alert rules as JSON.
grafana-util status resource list alert-rules --profile prod --output-format json
```

```bash
# List public-preview notification routing trees.
grafana-util status resource list routing-trees --profile prod --api-mode v1beta1 --namespace default --output-format json
```

## Related commands
- [resource](./resource.md)
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource get](./resource-get.md)
