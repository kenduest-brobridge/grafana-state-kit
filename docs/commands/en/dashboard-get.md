# dashboard get

Pass a UID from dashboard list to print the JSON draft. Add `--output` to save a new file. The legacy `--dashboard-uid` form still requires `--output`. Drafts can include query text, so protect terminal and CI logs.

```bash
# Print the dashboard draft.
grafana-util dashboard get cpu-main --profile dev
```

## Purpose
Get one live dashboard into an API-safe local JSON draft.

## When to use
Use this when you need a local copy of one live dashboard for review, patching, cloning, or later publish work.

## Key flags
- `grafana-util dashboard get cpu-main --ownership --profile dev` prints only UID and ownership. Edit the repository for `git-sync-managed` or the provisioning file for `file-provisioned`. `managed-unknown` indicates an unidentified manager. `api-managed` does not guarantee write access. Omit `--output` for this summary.
- `--dashboard-uid`: live Grafana dashboard UID to fetch.
- `--output`: write the fetched draft to this path.
- Shared live flags: `--url`, `--token`, `--basic-user`, `--basic-password`, `--profile`.

## Examples
```bash
# Fetch one live dashboard into an API-safe local JSON draft.
grafana-util dashboard get --profile prod --dashboard-uid cpu-main --output ./cpu-main.json
```

```bash
# Fetch one live dashboard into an API-safe local JSON draft.
grafana-util dashboard get --profile prod --url http://localhost:3000 --basic-user admin --basic-password admin --dashboard-uid cpu-main --output ./cpu-main.json
```

## Related commands
- [dashboard clone](./dashboard-clone.md)
- [dashboard patch](./dashboard-patch.md)
- [dashboard review](./dashboard-review.md)
