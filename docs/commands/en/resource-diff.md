# `grafana-util status resource diff`

## Purpose
Compare two resource inventories without a connection to Grafana.

## Key flags
- `--before`: earlier export file.
- `--after`: later file from the same source ID, namespace and kind.
- `--full-visibility`: assert that both complete reads could see all objects. Only then are missing names reported as deleted.

## Notes
JSON reports added, changed, deleted and unknown names. A version change counts as a change even when the visible summary is identical. Unknown or unauthorized comparisons exit nonzero, including with full visibility.

## Examples
```bash
# Compare two local resource snapshots.
grafana-util status resource diff --before before.json --after after.json
```

## Related commands
- [resource](./resource.md)
- [resource export](./resource-export.md)
