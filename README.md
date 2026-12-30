# grafana-state-kit
### Manage Grafana dashboards, datasources, alerts and access from the terminal

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/tags)

English | [繁體中文](./README.zh-TW.md)

**List resources, back up a dashboard or compare local files with Grafana.**

With a configured profile, try `grafana-util dashboard list --profile dev` or `grafana-util alert list --profile dev`. Compare a dashboard export with `grafana-util dashboard diff ./dashboards --profile dev`. Rust imports and restores preview by default. Use `--yes` to execute the default action. Import with `--overwrite` writes immediately, including updates to existing resources. Use `--overwrite --dry-run` to preview those updates.

For batches, the optional review-first workflow uses `workspace preview` to inspect changes and `workspace apply --live` to write a saved plan.

With `GRAFANA_API_TOKEN` set in your shell, save its variable name and preview a round trip:

```bash
# Save the token variable name in the dev profile.
grafana-util config profile add dev --url https://grafana.example.com --token-env GRAFANA_API_TOKEN
# Export dashboards from dev to a local directory.
grafana-util dashboard export --profile dev --output-dir ./dashboards
# Compare live dashboards with the local files.
grafana-util dashboard diff ./dashboards --profile dev
# Preview updates to existing dashboards.
grafana-util dashboard import ./dashboards --profile dev --overwrite --dry-run
```

Use `diff` for content changes, `dashboard plan` for proposed actions and `import` to check the exact import. Existing UIDs are protected by default. See `grafana-util dashboard import --help-full` for guarded updates and recovery.

To update selected dashboards in a terminal, run `grafana-util dashboard import ./dashboards --profile dev --interactive --overwrite --backup-dir ./before`. Review the selection before confirming.

Preview updates to existing dashboards with `grafana-util dashboard restore ./before --profile dev`. To recreate only missing dashboards, preview `grafana-util dashboard import ./before --profile dev --missing-only`. Check the selection before adding `--yes`. For a revision stored in Grafana, see `grafana-util dashboard history restore --help`.

For `dashboard diff`, `alert diff` and `datasource diff`, exit code `0` means a match, `1` means differences and `2` means the comparison failed.

For one dashboard, export with `grafana-util dashboard export --profile dev --dashboard-uid cpu --output-dir ./one`. Compare with `grafana-util dashboard diff ./one/share/cpu.classic.json --profile dev` and preview with `grafana-util dashboard import ./one/share/cpu.classic.json --profile dev`.

Dashboard diff and import detect files and directories automatically. Check `selected=` on stderr. A mixed backup can now compare native v2 instead of Classic. To keep Classic or use `--ensure-folders`, pass `--input-format raw` to both commands.

On export, `--overwrite` replaces local files. On import it writes to Grafana. Check the destination before running it. The CLI reports the server and scope on stderr. Dashboard, datasource and access overwrites can use `--if-match` to detect changes since preview. Alert overwrites require it.

To recover datasource or access changes, preview the saved `before-*` directory with the same import command, target and scope using `--overwrite --dry-run`. Remove `--dry-run` to write. Recovery covers existing resources and visible settings only. It cannot undo new creations or restore previous secret values. Treat backup directories as sensitive. See [datasources](docs/commands/en/datasource-import.md) and [team access](docs/commands/en/access-team.md).

For pending single-org changes, the overwrite preview prints a command with `--if-match` to stderr. Check the destination before running it. To keep backups outside the project, choose a new path such as `--backup-dir "$HOME/dashboards-before"`. After an interruption, check the backup and live state before retrying. Prefer `--token-env` or `--password-env` for scripts. Saving a plaintext credential prints a warning.

Keep passwords and tokens out of command arguments and scripts. To move alerts, preview a Classic bundle with `grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json`. Review the file, then use `--if-match @preview.json` in place of `--dry-run --json > preview.json`. See [alert import](./docs/commands/en/alert-import.md) and [alert restore](./docs/commands/en/alert-restore.md) for backup and recovery.

Developer note:

This tool came from recurring Grafana work that did not have one convenient support path:

1. Dashboard development often starts in a lab or local Grafana instance, then the same dashboard needs to be exported and reused elsewhere.
2. Dashboard changes may happen through the Grafana web UI, or through an AI agent editing local Grafana JSON files directly.
3. Customer dashboards often need to be exported, adjusted, and imported again, but the safer path is to bring them into a local developer Grafana first.
4. Operators often need to inventory which dashboards use which data sources, which users and teams exist, and how accounts, groups, and permissions are shaped.

Grafana itself does not make those workflows especially convenient for dashboard developers, SREs, or internal users. `grafana-state-kit` exists to make those operational loops easier to review and repeat through the `grafana-util` CLI.

## Before / After

| Before | After |
| :--- | :--- |
| Live checks, local JSON edits, dashboard exports, and apply steps are handled through separate scripts or UI clicks. | Start with `grafana-util status live`, inspect the workspace, run `grafana-util workspace preview`, then apply only after review. |
| Dashboard dependency review means manually opening panels and data source settings. | Run `grafana-util dashboard dependencies --input-dir ./dashboards/raw --input-format raw --output-format text` to produce a reviewable dependency report. |

Common uses:

| You want to... | Start with |
| :--- | :--- |
| check a saved profile and Grafana health | `grafana-util config profile validate --live` |
| save a reusable connection | `grafana-util config profile add ...` |
| export or review dashboards | `grafana-util dashboard export`, `grafana-util dashboard summary` for live review, or `grafana-util dashboard dependencies` for local/export review |
| preview several resources together | `grafana-util workspace preview` and optionally `--save-plan plan.json`. Use `workspace ci` for automation. |
| work on alerts or routes | `grafana-util alert plan --desired-dir ./alerts/desired` or `alert preview-route` |
| manage users, teams, orgs, or service accounts | `grafana-util access ...` |

The CLI is organized around these command families: `status`, `workspace`, `dashboard`, `datasource`, `alert`, `access`, and `config profile`. Use the handbook for workflow context and the command reference for exact syntax.

## Grafana version support

`grafana-util` supports Grafana **12.0+**. The compatibility matrix covers the
Grafana 12.0 floor, current released Grafana 12, and current released Grafana
13. Optional APIs that are absent on a supported version are reported as
unavailable only for HTTP `404`; authentication, authorization, malformed
response, and server failures remain errors.

Supported Grafana surfaces:

| Area | What is covered | Good first command |
| :--- | :--- | :--- |
| Dashboards | Browse, list, export/import, diff, review, patch, publish, history, dependency analysis, policy checks, and dashboard conversion for reuse across environments. | `grafana-util dashboard browse` |
| Datasources | Inventory, export/import, diff, create/modify/delete, secret-aware recovery, and type discovery. | `grafana-util datasource list` |
| Alerting | Rules, contact points, mute timings, templates, notification routes, review plans, apply flows, and route previews. | `grafana-util alert plan --desired-dir ./alerts/desired` |
| Access | Orgs, users, teams, service accounts, service-account tokens, export/import, diff, and delete review. | `grafana-util access user list` |
| Status and workspace | Live readiness, resource inventory, local workspace scan/test/preview/package/apply, and CI-friendly checks. | `grafana-util status live` |
| Profiles and secrets | Repo-local connection profiles with direct flags, environment-backed auth, prompted input, and multiple credential storage options. | `grafana-util config profile add --help` |

---

## Install

Install the latest release:

```bash
# Run this example command.
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | sh
```

Install the latest release and write shell completion for your current shell:

```bash
# Run this example command.
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | INSTALL_COMPLETION=auto sh
```

Install interactively, then choose the install directory and shell completion setup when prompted:

```bash
# Run this example command.
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | sh -s -- --interactive
```

Install a specific version:

```bash
# Run this example command.
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/v0.14.0/scripts/install.sh | VERSION=0.14.0 sh
```

Install into a custom directory:

```bash
# Run this example command.
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | BIN_DIR="$HOME/.local/bin" sh
```

Local installer help:

```bash
sh ./scripts/install.sh --help
```

Install and verify a local checkout build through the same installer path:

```bash
# Run this example command.
make install-local-interactive
```

- **Releases**: [GitHub releases](https://github.com/kenduest-brobridge/grafana-state-kit/releases)
- **Latest vs pinned installs**: `VERSION=latest` follows the repository's latest published GitHub release; if you need one fixed installer and one fixed asset version, fetch `scripts/install.sh` from the same release tag path
- **Binaries**: standard `linux-amd64` and `macos-arm64` artifacts
- **Default path**: `/usr/local/bin` if writable, otherwise `$HOME/.local/bin`
- **Completion**: set `INSTALL_COMPLETION=auto`, `INSTALL_COMPLETION=bash`, or `INSTALL_COMPLETION=zsh` to install completion from the downloaded binary
- **Interactive install**: use `sh -s -- --interactive` after the pipe to answer install directory and completion prompts; Zsh installs can also update `~/.zshrc` so `~/.zfunc` loads before `compinit`
- **Local install test**: use `make install-local` or `make install-local-interactive` to install a local checkout build through `scripts/install.sh`

Shell completion:

```bash
# Bash
mkdir -p ~/.local/share/bash-completion/completions
grafana-util completion bash > ~/.local/share/bash-completion/completions/grafana-util
```

```zsh
# Zsh
mkdir -p ~/.zfunc
grafana-util completion zsh > ~/.zfunc/_grafana-util
```

For Zsh, make sure `~/.zfunc` is in `fpath` before `compinit`. Interactive installs can add that block to `~/.zshrc` for you and clear stale `.zcompdump*` completion caches.

---

## First Run

Three steps to your first working session:

```bash
# 1. Confirm the CLI is installed.
grafana-util --version
```

```bash
# 2. Run one read-only live check.
grafana-util status live \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

```bash
# 3. Set GRAFANA_PASSWORD separately. Save only its variable name.
grafana-util config profile add dev \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --password-env GRAFANA_PASSWORD
```

After that:

- learn the workflow: [New User Path](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-new-user.html)
- look up exact syntax: [Command Reference](https://kenduest-brobridge.github.io/grafana-state-kit/commands/en/index.html)

---

## Example Commands

Check that Grafana is reachable:

```bash
# Run this example command.
grafana-util status live --profile prod --output-format interactive
```

Save a reusable connection profile:

```bash
# Run this example command.
grafana-util config profile add prod \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --password-env GRAFANA_PASSWORD
```

Export dashboards:

```bash
# Run this example command.
grafana-util dashboard export --profile prod --output-dir ./backup --overwrite
```

List dashboards using a specified connection profile:

```bash
# Run this example command.
grafana-util dashboard list --profile prod
```

List datasources:

```bash
# Run this example command.
grafana-util datasource list --profile prod
```

Look up exact syntax for a command family:

```bash
# List public command paths.
grafana-util --help-flat
# Find dashboard operations.
grafana-util dashboard --help
# Check import arguments before restoring.
grafana-util dashboard import --help
# Find profile management commands.
grafana-util config profile --help
```

---

## Docs

Handbook for workflow context; command reference for exact CLI syntax.

- [Published docs](https://kenduest-brobridge.github.io/grafana-state-kit/)
- First-time setup: [Getting Started](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/getting-started.html) and [New User Path](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-new-user.html)
- Operator workflow: [Operator Handbook](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/index.html) and [SRE / Ops Path](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-sre-ops.html)
- Exact CLI syntax: [Command Reference](https://kenduest-brobridge.github.io/grafana-state-kit/commands/en/index.html) and `grafana-util --help`
- [Troubleshooting](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/troubleshooting.html)

For in-repo doc maintenance:

- **Local HTML docs portal**: [docs/html/index.html](./docs/html/index.html)
- **Maintainer guide**: [docs/DEVELOPER.md](./docs/DEVELOPER.md)
- **Manpage source**: [docs/man/grafana-util.1](./docs/man/grafana-util.1)

By role:

- [New user](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-new-user.html)
- [SRE / operator](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-sre-ops.html)
- [Automation / CI owner](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/en/role-automation-ci.html)
- **Maintainer / developer**: [docs/DEVELOPER.md](./docs/DEVELOPER.md)

---

## Development Status

This project is under active development. CLI paths, help output, examples, and documentation structure may change between releases. Always prefer the command reference and `--help` output over examples from older issues or prior revisions.

---

## Contributing

For implementation setup and maintainer guidance, use [docs/DEVELOPER.md](./docs/DEVELOPER.md).
