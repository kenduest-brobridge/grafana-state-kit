# `grafana-util access service-account`

Imports preview by default. Review changes with `--overwrite --dry-run`. Removing `--dry-run` writes immediately. Using `--yes` alone is an error.

## Purpose

List live or local Grafana service accounts, create, export, import, diff, or delete Grafana service accounts, and manage their tokens.

## When to use

- Inspect service-account inventory.
- Inspect service accounts from a live Grafana server or from a local export bundle.
- Create or update service-account bundles.
- Generate or delete service-account tokens.

## Before / After

- **Before**: service-account work often starts with a manual UI lookup and a one-off token action.
- **After**: one namespace covers service-account inventory, bundle management, token creation, and token deletion with repeatable CLI input.

## What success looks like

- service-account changes stay tied to one named identity instead of a loose UI click path
- token operations are explicit enough to review or script
- inventory and bundle output can be passed to later access or workspace workflows without guesswork

## Failure checks

- if a token add or delete fails, recheck whether the service account name or ID matches the target environment
- if token creation fails with an expiration message, check the target Grafana server token lifetime settings before retrying with `--seconds-to-live`
- if an inventory listing looks incomplete, confirm auth scope and org context before assuming the service account is missing
- if the output is going into another step, pick the exact `--output-format` you want rather than relying on a default

## Import notes

- Service-account import validates roles before writing. Supported roles are `None`, `Viewer`, `Editor`, and `Admin`.
- `--overwrite --dry-run --output-format table` or `--overwrite --dry-run --json` reports `status`, blocked invalid roles, and target service-account evidence before live writes.
- `Admin` role plans include an operator warning because Grafana still enforces the caller's org role and RBAC permissions at apply time.

## Overwrite and backup

On export, `--overwrite` replaces local files. On import, it writes to Grafana. Before updating matching records, the CLI saves their current values in `service-accounts.json` in a private `before-*` directory beside the input. Use `--backup-dir NEW` to choose an unused directory outside the input.

To stop the write if the input or target changes, save a JSON preview outside the input. Review it, then replace `--dry-run --json > preview.json` with `--if-match @preview.json` and keep `--overwrite` to write.

```bash
# Preview changes to service accounts.
grafana-util access service-account import --profile admin --input-dir ./access-service-accounts --overwrite --dry-run --json > preview.json
```

To write directly without checking a saved preview, use the following command.

```bash
# Apply changes to service accounts now.
grafana-util access service-account import --profile admin --input-dir ./access-service-accounts --overwrite
```

## Import recovery

Reimport the backup in the original organization. Check the role and disabled state before writing. Recovery stops on missing or mismatched identities and leaves newly created accounts in place. Tokens cannot be restored from this backup. If the fingerprint no longer matches, inspect both the input and the live account before previewing again.

Replace `./before` with the actual backup directory. `diff` lists live records outside the backup as `extra-live`. Reimport leaves those records in place.

```bash
# Compare live service accounts with the backup.
grafana-util access service-account diff --profile admin --diff-dir ./before
```

```bash
# Preview recovery of service accounts.
grafana-util access service-account import --input-dir ./before --profile admin --overwrite --dry-run --json > recovery.json
# Review the preview before writing.
grafana-util access service-account import --input-dir ./before --profile admin --overwrite --if-match @recovery.json
```

## Key flags

- `list`: `--input-dir`, `--query`, `--output-columns`, `--list-columns`, `--page`, `--per-page`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `add`: `--name`, `--role`, `--disabled`, `--json`
- `export` and `diff`: `--output-dir` or `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--table`, `--json`, `--output-format`
- `delete`: `--name`, `--service-account-id`, `--prompt`, `--yes`, `--json`
- `token add`: `--service-account-id` or `--name`, `--token-name`, `--seconds-to-live`, `--json`
- `token delete`: `--service-account-id` or `--name`, `--token-id` or `--token-name`, `--prompt`, `--yes`, `--json`

## Examples

When `--output-dir` is omitted, `access service-account export` writes to the profile artifact workspace under `access/service-accounts/`. Use `--run timestamp` for a fresh timestamped run or `--run-id <name>` for a deterministic run. Later local reads, imports, and diffs can use `--local`, `--run latest`, or `--run-id <name>`.

```bash
# Inspect service accounts before creating or deleting a token.
grafana-util access service-account list --url http://localhost:3000 --basic-user admin --basic-password admin --output-format text
```

```bash
# Review a saved service-account bundle before replaying it.
grafana-util access service-account list --input-dir ./access-service-accounts --output-format table
```

```bash
# Export service accounts into the profile artifact workspace with a timestamped run id.
grafana-util access service-account export --profile prod --run timestamp --overwrite
```

```bash
# Dry-run import from the latest profile artifact workspace service-account run.
grafana-util access service-account import --profile prod --local --overwrite --dry-run --output-format table
```

```bash
# Create a service account for repeatable deployment automation.
grafana-util access service-account add --url http://localhost:3000 --basic-user admin --basic-password admin --name deploy-bot --role Editor --json
```

```bash
# Issue a named token for one service account.
grafana-util access service-account token add --profile prod --name deploy-bot --token-name nightly
```

```bash
# Prompt for one service account, confirm it, and then delete it.
grafana-util access service-account delete --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --prompt
```

## Related commands

- [access](./access.md)
- [access service-account token](./access-service-account-token.md)
- [access user](./access-user.md)
