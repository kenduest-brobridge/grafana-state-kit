# `grafana-util access team`

Imports preview by default. Review changes with `--overwrite --dry-run`. Removing `--dry-run` writes immediately. Use `--yes` alone to create missing teams and skip existing teams. To approve team membership removals, use `--overwrite --yes`.

## Purpose

List or browse live and local Grafana teams, create, modify, export, import, diff, or delete Grafana teams.

## When to use

- Inspect team inventory and team memberships.
- Inspect teams from a live Grafana server or from a local export bundle.
- Create or update team membership and admin assignments.
- Export or import team bundles.
- Remove a team by id or exact name.

## Before / After

- **Before**: team membership changes often happen through UI side menus or scattered scripts.
- **After**: one namespace handles inventory, membership updates, export/import, and deletion with the same auth model.

## What success looks like

- team membership changes stay tied to an exact team id or name
- admin assignments are visible before you add or remove members
- exported bundles can be reused in another environment without re-creating the team by hand

## Failure checks

- if list, add, modify, or delete fails, confirm the team exists in the selected org and the auth scope is correct
- if membership looks incomplete, recheck the exact member names and whether `--with-members` was set
- if import reports a blocked membership update, check whether the target team is provisioned or whether each member identity resolves to a live org user with an email address
- if an import behaves unexpectedly, verify the workspace package and the target environment before retrying

## Import notes

- Team import accepts exported member identities, but Grafana's bulk membership API applies members by email. The importer resolves login, email, or user id against live org users before apply.
- `--overwrite --dry-run --output-format table` or `--overwrite --dry-run --json` reports blocked provisioned-team updates before live writes.

## Overwrite and backup

On export, `--overwrite` replaces local files. On import, it writes to Grafana. Before updating matching records, the CLI saves their current values in `teams.json` in a private `before-*` directory beside the input. Use `--backup-dir NEW` to choose an unused directory outside the input.

To stop the write if the input or target changes, save a JSON preview outside the input. Review it, then replace `--dry-run --json > preview.json` with `--if-match @preview.json` and keep `--overwrite` to write.

```bash
# Preview changes to teams and memberships.
grafana-util access team import --profile admin --input-dir ./access-teams --overwrite --dry-run --json > preview.json
```

To write directly without checking a saved preview, use the following command.

```bash
# Apply changes to teams and memberships now.
grafana-util access team import --profile admin --input-dir ./access-teams --overwrite
```

## Import recovery

Reimport the team backup in the original organization. Compare the proposed membership with the live roster. Include `--yes` only after checking removals. The optional fingerprint detects changes since preview. If a team identity is missing or different, stop and investigate. Recovery leaves new teams in place.

Replace `./before` with the actual backup directory. `diff` lists live records outside the backup as `extra-live`. Reimport leaves those records in place. If all membership lists in the backup are empty, `diff` skips membership comparisons. Check the import preview for removals.

```bash
# Compare live teams and memberships with the backup.
grafana-util access team diff --profile admin --diff-dir ./before
```

```bash
# Preview recovery of teams and memberships.
grafana-util access team import --input-dir ./before --profile admin --overwrite --dry-run --json > recovery.json
# Review the preview before writing.
grafana-util access team import --input-dir ./before --profile admin --overwrite --if-match @recovery.json --yes
```

## Key flags

- `list`: `--input-dir`, `--query`, `--name`, `--with-members`, `--output-columns`, `--list-columns`, `--page`, `--per-page`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `browse`: `--input-dir`, `--query`, `--name`, `--with-members`, `--page`, `--per-page`
- `add`: `--name`, `--email`, `--member`, `--admin`, `--json`
- `modify`: `--team-id`, `--name`, `--add-member`, `--remove-member`, `--add-admin`, `--remove-admin`, `--json`
- `export` and `diff`: `--output-dir` or `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`, `--with-members`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--table`, `--json`, `--output-format`, `--yes`
- `delete`: `--team-id`, `--name`, `--prompt`, `--yes`, `--json`

## Examples

When `--output-dir` is omitted, `access team export` writes to the profile artifact workspace under `access/teams/`. Use `--run timestamp` for a fresh timestamped run or `--run-id <name>` for a deterministic run. Later local reads, imports, and diffs can use `--local`, `--run latest`, or `--run-id <name>`.

```bash
# Inspect team membership before adding or removing people.
grafana-util access team list --url http://localhost:3000 --basic-user admin --basic-password admin --output-format text
```

```bash
# Review a saved team bundle before replaying it.
grafana-util access team list --input-dir ./access-teams --output-format table
```

```bash
# Browse one saved team bundle interactively without touching Grafana.
grafana-util access team browse --input-dir ./access-teams --name platform-team
```

```bash
# Export teams into the profile artifact workspace with a timestamped run id.
grafana-util access team export --profile prod --run timestamp --with-members --overwrite
```

```bash
# Create a team with explicit member and admin assignments.
grafana-util access team add --url http://localhost:3000 --basic-user admin --basic-password admin --name platform-team --email platform@example.com --member alice --admin alice --json
```

```bash
# After reviewing the preview, write team changes and approve membership removals.
grafana-util access team import --profile admin --input-dir ./access-teams --overwrite --yes
```

```bash
# Dry-run import from the latest profile artifact workspace team run.
grafana-util access team import --profile prod --local --overwrite --dry-run --output-format table
```

```bash
# Prompt for one team, confirm it, and then delete it.
grafana-util access team delete --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --prompt
```

## Related commands

- [access](./access.md)
- [access user](./access-user.md)
- [access org](./access-org.md)
- [access service-account](./access-service-account.md)
