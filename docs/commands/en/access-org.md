# `grafana-util access org`

Imports preview by default. Review changes with `--overwrite --dry-run`. Removing `--dry-run` writes immediately. Using `--yes` alone is an error.

## Purpose

List live or local Grafana organizations, create, modify, export, import, diff, or delete Grafana organizations.

## When to use

- Inspect organization inventory and org users.
- Inspect organizations from a live Grafana server or from a local export bundle.
- Create a new organization or rename an existing one.
- Export or import org bundles between environments.
- Remove an organization by id or exact name.

## Before / After

- **Before**: org administration often starts as a one-off admin click path or a script that only works in one environment.
- **After**: one namespace covers inventory, rename, export/import, and deletion with repeatable admin-backed access.

## What success looks like

- org names and ids stay exact across inventory and workspace flows
- export and import bundles can be reused when moving between environments
- privileged actions stay tied to an explicit admin-backed profile instead of an ad hoc token

## Failure checks

- if a create, rename, export, import, or delete step fails, confirm the selected profile has the required admin privileges
- if a name-based lookup returns the wrong org, recheck the exact org id or exact name before retrying
- if bundle import or export looks incomplete, confirm you are targeting the expected environment

## Overwrite and backup

On export, `--overwrite` replaces local files. On import, it writes to Grafana. Before updating matching records, the CLI saves their current values in `orgs.json` in a private `before-*` directory beside the input. Use `--backup-dir NEW` to choose an unused directory outside the input.

Use `--overwrite --dry-run --json` to save the proposed changes and fingerprint. A text preview also prints the fingerprint on stderr.

```bash
# Preview changes to organizations.
grafana-util access org import --profile admin --input-dir ./access-orgs --overwrite --dry-run
```

To write directly without checking a saved preview, use the following command.

```bash
# Apply changes to organizations now.
grafana-util access org import --profile admin --input-dir ./access-orgs --overwrite
```

## Import recovery

Pass the saved preview with `--if-match @org-preview.json`. If it expires because the input or target changed, review the changes and preview again. Reimporting the backup requires the original target and matching identities. It does not delete new organizations. Added organization memberships remain in place.

Replace `./before` with the actual backup directory. `diff` lists live records outside the backup as `extra-live`. Reimport leaves those records in place.

```bash
# Compare live organizations with the backup.
grafana-util access org diff --profile admin --diff-dir ./before
```

```bash
# Preview recovery of organizations.
grafana-util access org import --input-dir ./before --profile admin --overwrite --dry-run --json > org-preview.json
# Review the preview before writing.
grafana-util access org import --input-dir ./before --profile admin --overwrite --if-match @org-preview.json
```

## Key flags

- `list`: `--input-dir`, `--org-id`, `--name`, `--query`, `--with-users`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `add`: `--name`, `--json`
- `modify`: `--org-id`, `--name`, `--set-name`, `--json`
- `export` and `diff`: `--org-id`, `--name`, `--output-dir` or `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`, `--with-users`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--json`
- `delete`: `--org-id`, `--name`, `--prompt`, `--yes`, `--json`

## Notes

- Use `--profile` for repeatable org inventory when the selected profile has the required admin privileges.
- Org administration is commonly broader than a narrow API token. Basic auth or an admin-backed profile is the safer default for create, rename, export, import, and delete flows.
- When an org bundle includes users, import dry-run checks live org users so role plans reflect the target environment. Externally synced user role changes are reported as blocked before apply.
- When `--output-dir` is omitted, `access org export` writes to the profile artifact workspace under `access/orgs/`. Use `--run timestamp` for a fresh timestamped run or `--run-id <name>` for a deterministic run. Later local reads, imports, and diffs can use `--local`, `--run latest`, or `--run-id <name>`.

## Examples

```bash
# Inspect org inventory before a rename or migration.
grafana-util access org list --profile prod --output-format text
```

```bash
# Review a saved org bundle before replaying it.
grafana-util access org list --input-dir ./access-orgs --output-format table
```

```bash
# Export org inventory into the profile artifact workspace with a timestamped run id.
grafana-util access org export --profile prod --run timestamp --with-users --overwrite
```

```bash
# Dry-run import from the latest profile artifact workspace org run.
grafana-util access org import --profile prod --local --overwrite --dry-run
```

```bash
# Rename one org after confirming the current org name.
grafana-util access org modify --url http://localhost:3000 --basic-user admin --basic-password admin --name platform --set-name platform-core --json
```

```bash
# Review the exact org name before changing it.
grafana-util access org modify --url http://localhost:3000 --basic-user admin --basic-password admin --name platform --set-name platform-core --json
```

```bash
# Remove one org only after checking the exact name.
grafana-util access org delete --url http://localhost:3000 --basic-user admin --basic-password admin --name platform --yes
```

```bash
# Prompt for one organization, confirm it, and then delete it.
grafana-util access org delete --url http://localhost:3000 --basic-user admin --basic-password admin --prompt
```

## Related commands

- [access](./access.md)
- [access user](./access-user.md)
- [access team](./access-team.md)
