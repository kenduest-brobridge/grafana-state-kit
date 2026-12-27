# `grafana-util status resource export`

`summary` and `export` save the same redacted inventory. It cannot be restored. An equal diff covers only the recorded fields.

## Purpose
Save a redacted inventory for offline review. It cannot restore resources.

## Key flags
- `--source-id`: supply a non-secret alias for the instance, org and read scope.
- `--output-file`: use a new JSON path for each attempt. Existing files are protected.
- `--namespace`: defaults to `default`.
- `--api-mode`: use auto or v2 for variables. The three rule kinds require v1beta1.

## Notes
Grafana 13.4.1 serves variables, app-alert-rules, recording-rules and rule-sequences. A failed API read writes a failure record without items and exits nonzero. The corresponding Grafana 12 endpoints returned 404 in testing.

## Examples
```bash
# Save a snapshot of app alert rules.
grafana-util status resource export app-alert-rules --api-mode v1beta1 --profile lab --source-id lab-org1 --output-file rules.json
```

## Related commands
- [resource](./resource.md)
- [resource diff](./resource-diff.md)
