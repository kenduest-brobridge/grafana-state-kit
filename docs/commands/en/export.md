# export

## Purpose
Export Grafana resources for backup, migration or inspection. Use dashboard raw files for CLI restore. Keep share files and summaries separate from backups.

## Which files can I restore?

| Files | How to use them |
| --- | --- |
| Dashboard `raw/` or a native `resource-v2/` export | Keep the index, folder metadata and original directory layout. Preview with [dashboard import](./dashboard-import.md) and `--dry-run`. |
| Dashboard `prompt/` or `share/` | Use Grafana to select the target datasources. A shared dashboard can lack folder or datasource bindings. Keep the original backup separately. |
| Alert `raw/` | Preview with [alert import](./alert-import.md). Check contact point secrets separately. |
| Datasource inventory or provisioning files | Check the format and target organization. Supply missing secrets via [datasource import](./datasource-import.md) and `--secret-values-file`. Store that file separately. |
| [Resource summary](./resource-export.md) | Compare recorded fields only. A summary cannot restore a resource. |

Dashboard import rejects external v2 query labels and Classic datasource prompts even after renaming. Files without these markers may look identical to native input. Renaming a file does not restore missing bindings.

## Subcommands

### Backup and artifact capture
- `export dashboard`: export dashboards into raw, prompt, and provisioning lanes.
- `export alert`: export alert resources into a local artifact tree.
- `export datasource`: export datasource inventory for review or restore.

### Access inventory capture
- `export access user`: export Grafana users.
- `export access org`: export Grafana org inventory.
- `export access team`: export Grafana teams.
- `export access service-account`: export service accounts.

## Examples
### Dashboard backup
```bash
# Run this example command.
grafana-util export dashboard --output-dir ./dashboards --overwrite
```

### Alert backup
```bash
# Run this example command.
grafana-util export alert --output-dir ./alerts --overwrite
```

### Datasource inventory
```bash
# Run this example command.
grafana-util export datasource --output-dir ./datasources
```

### Access inventory
```bash
# Run this example command.
grafana-util export access service-account --output-dir ./access-service-accounts
```

## Related commands

- [dashboard export](./dashboard-export.md)
- [alert export](./alert-export.md)
- [datasource export](./datasource-export.md)
- [access](./access.md)
