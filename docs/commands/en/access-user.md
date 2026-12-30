# `grafana-util access user`

Imports preview by default. Review changes with `--overwrite --dry-run`. Removing `--dry-run` writes immediately. Using `--yes` alone is an error. To approve team membership removals, use `--overwrite --yes`.

## Purpose

List or browse live and local Grafana users, create, modify, export, import, diff, or delete Grafana users.

## When to use

- Inspect users in the current org or in global admin scope.
- Inspect users from a live Grafana server or from a local export bundle.
- Create or update users with login, email, role, and admin settings.
- Export and import user inventory bundles.
- Remove users from the org membership or from the global registry.

## Before / After

- **Before**: user lifecycle work is often split across org settings, admin screens, and one-off export or import scripts.
- **After**: one namespace covers inventory, create/update, export/import, and targeted removal with the same auth model.

## What success looks like

- created or modified users have the expected login, email, and role
- inventory and bundles can be diffed before deletion or migration
- membership scope stays explicit, so you do not accidentally manage the wrong org or global registry
- machine-readable `list` / export output includes structured `origin` and `lastActive` user metadata for automation and audits

## Failure checks

- if list, add, or delete looks empty or wrong, confirm the selected profile or auth token has the right org or admin scope
- if create or modify fails, recheck login or email uniqueness and whether the selected scope is org or global
- if import reports a blocked update, check whether the target user is external, externally synced, or managed by a provisioned identity source
- if an import does not behave as expected, verify the bundle source and the target scope before retrying

## Import notes

- User import treats `id`, `userId`, `uid`, `authLabels`, and external/provisioned flags as target evidence, not portable identity.
- `--overwrite --dry-run --output-format table` or `--overwrite --dry-run --json` reports blocked profile, org role, or Grafana admin updates before live writes when Grafana marks the target user as externally managed.
- `modify` uses the same Grafana-source guardrails before any write: external or provisioned users block profile/password changes, externally synced users block org-role changes, and externally synced Grafana-admin state blocks admin changes.

## Overwrite and backup

On export, `--overwrite` replaces local files. On import, it writes to Grafana. Before updating matching records, the CLI saves their current values in `users.json` in a private `before-*` directory beside the input. Use `--backup-dir NEW` to choose an unused directory outside the input.

To stop the write if the input or target changes, save a JSON preview outside the input. Review it, then replace `--dry-run --json > preview.json` with `--if-match @preview.json` and keep `--overwrite` to write.

```bash
# Preview changes to organization users and roles.
grafana-util access user import --profile admin --input-dir ./access-users --scope org --overwrite --dry-run --json > preview.json
```

To write directly without checking a saved preview, use the following command.

```bash
# Apply changes to organization users and roles now.
grafana-util access user import --profile admin --input-dir ./access-users --scope org --overwrite
```

## Import recovery

Reimport the backup on the original target with the same `--scope org` or `--scope global`. Org user backups track team membership but omit the Team Admin role. Use a team export with `--with-members` to preserve that role. Check membership removals before including `--yes`. Recovery stops on missing or mismatched identities and leaves new users in place. Backups exclude passwords.

Replace `./before` with the actual backup directory. `diff` lists live records outside the backup as `extra-live`. Reimport leaves those records in place. If all membership lists in the backup are empty, `diff` skips membership comparisons. Check the import preview for removals.

```bash
# Compare live organization users and roles with the backup.
grafana-util access user diff --profile admin --diff-dir ./before --scope org
```

```bash
# Preview recovery of organization users and roles.
grafana-util access user import --input-dir ./before --profile admin --scope org --overwrite --dry-run --json > recovery.json
# Review the preview before writing.
grafana-util access user import --input-dir ./before --profile admin --scope org --overwrite --if-match @recovery.json --yes
```

## Key flags

- `list`: `--input-dir`, `--scope`, `--all-orgs`, `--query`, `--login`, `--email`, `--org-role`, `--grafana-admin`, `--with-teams`, `--output-columns`, `--list-columns`, `--page`, `--per-page`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `browse`: `--input-dir`, `--scope`, `--all-orgs`, `--current-org`, `--query`, `--login`, `--email`, `--org-role`, `--grafana-admin`, `--page`, `--per-page`
- `add`: `--login`, `--email`, `--name`, `--password` or `--password-file` or `--prompt-user-password`, `--org-role`, `--grafana-admin`, `--json`
- `modify`: `--user-id`, `--login`, `--email`, `--set-login`, `--set-email`, `--set-name`, `--set-password` or `--set-password-file` or `--prompt-set-password`, `--set-org-role`, `--set-grafana-admin`, `--json`
- `export` and `diff`: `--output-dir` or `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`, `--scope`, `--with-teams`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--scope`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--table`, `--json`, `--output-format`, `--yes`
- `delete`: `--user-id`, `--login`, `--email`, optional `--scope`, `--prompt`, `--yes`, `--json`

## Examples

When `--output-dir` is omitted, `access user export` writes to the profile artifact workspace under `access/users/`. Use `--run timestamp` for a fresh timestamped run or `--run-id <name>` for a deterministic run. Later local reads, imports, and diffs can use `--local`, `--run latest`, or `--run-id <name>`.

```bash
# Inspect users in one org before changing membership or roles.
grafana-util access user list --url http://localhost:3000 --basic-user admin --basic-password admin --scope org --output-format text
```

```bash
# Review a saved user bundle without touching Grafana.
grafana-util access user list --input-dir ./access-users --output-format table
```

```bash
# Browse one saved user bundle interactively without touching Grafana.
grafana-util access user browse --input-dir ./access-users --login alice
```

```bash
# Export users into the profile artifact workspace with a timestamped run id.
grafana-util access user export --profile prod --run timestamp --scope org --overwrite
```

```bash
# Dry-run import from the latest profile artifact workspace user run.
grafana-util access user import --profile prod --local --overwrite --dry-run --output-format table
```

```bash
# Create one user with explicit auth and org scope.
grafana-util access user add --url http://localhost:3000 --basic-user admin --basic-password admin --login alice --email alice@example.com --name Alice --password secret
```

```bash
# Delete one account after checking the current org users.
grafana-util access user delete --url http://localhost:3000 --basic-user admin --basic-password admin --login temp-user --scope global --yes --json
```

```bash
# Prompt for one user, confirm the target, and then delete it.
grafana-util access user delete --url http://localhost:3000 --basic-user admin --basic-password admin --scope global --prompt
```

```bash
# Prompt for the delete scope first, then select one user and confirm the delete.
grafana-util access user delete --url http://localhost:3000 --basic-user admin --basic-password admin --prompt
```

## Related commands

- [access](./access.md)
- [access org](./access-org.md)
- [access team](./access-team.md)
- [access service-account](./access-service-account.md)
