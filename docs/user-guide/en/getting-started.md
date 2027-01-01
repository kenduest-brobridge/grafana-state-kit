# Getting started

## Who It Is For

Engineers installing the CLI for the first time or upgrading from v0.14.0.

## Primary Goals

Install `grafana-util`, check the server and list the dashboards your account can read. For repeat use, save the URL and token variable name in a [profile](../../commands/en/profile.md).

## Step 1: Installation

Choose one installation method. The [release page](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest) lists the available archives. Tagged CI builds publish `tar.gz` archives only. The x86-64 RPM and SHA256SUMS are available only when a release publishes them together.

### Linux x86-64 / macOS Apple Silicon

```bash
# Download the installer into the current directory.
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh -o install-grafana-util.sh
# Inspect the options before installing.
sh install-grafana-util.sh --help
# Install the latest published release.
sh install-grafana-util.sh
```

The installer chooses `/usr/local/bin` if writable, otherwise `$HOME/.local/bin`. Follow its PATH instructions. To change the last command, choose one of these options.

| Goal | Command |
| --- | --- |
| Choose the directory and completion interactively | `sh install-grafana-util.sh --interactive` |
| Install for this user | `BIN_DIR="$HOME/.local/bin" sh install-grafana-util.sh` |
| Enable [Bash or Zsh completion](../../commands/en/completion.md) | `INSTALL_COMPLETION=auto sh install-grafana-util.sh` |

### Pin a release

Use the same version for the script and archive. This example deliberately installs v0.14.0.

```bash
# Pin both downloads to v0.14.0.
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/v0.14.0/scripts/install.sh -o install-v0.14.0.sh &&
  VERSION=0.14.0 sh install-v0.14.0.sh
```

### Rocky Linux 9 x86-64 (RPM)

Use this method only if the release lists both the RPM and SHA256SUMS. Download both from the same release. Replace the example filename with the file you downloaded. The package owns `/usr/local/bin/grafana-util`. Removing it also removes any binary it replaced at that path.

```bash
# Install only if the checksum matches.
rpm_file=grafana-util-0.14.0-1.x86_64.rpm
grep -F " $rpm_file" SHA256SUMS | sha256sum -c - &&
  sudo dnf install "./$rpm_file"
```

## Before / After

Run `grafana-util --version` and `grafana-util dashboard import --help` before following import examples. In v0.14.0, always use `--dry-run` for a preview. This checkout, planned for v0.15.0 and not yet released, previews by default, needs `--yes` to create dashboards and supports [`dashboard restore`](../../commands/en/dashboard-restore.md). On this checkout, `dashboard import --overwrite` writes immediately. Add `--dry-run` to preview overwrites.

## What success looks like

The shell finds `grafana-util` and prints the expected version. After connecting, `grafana-util dashboard list --profile dev` lists accessible dashboards.

## Failure checks

Use `command -v grafana-util` to check which installation is active. If the server responds but dashboard reads fail, check the organization and token permissions. See [Troubleshooting](troubleshooting.md).

## Step 2: Connection Patterns And Profile Files

Profile workflows are repo-local. `grafana-util config profile` works against `grafana-util.yaml` in the current working directory by default, or against the file pointed to by `GRAFANA_UTIL_CONFIG`.

The same profile file can also own export artifacts. Put `artifact_root: .grafana-util/artifacts` next to the `profiles:` block when you want dashboard, snapshot, datasource, and access exports to land in one predictable workspace instead of repeating `--output-dir`.

Relative `artifact_root` values are resolved from the directory that contains `grafana-util.yaml`, not from whatever directory happens to run the command. If the key is omitted, the default is `.grafana-util/artifacts` beside the config file. Use the root `--config <file>` flag or `GRAFANA_UTIL_CONFIG` when the profile file is not in the current directory.

```yaml
artifact_root: .grafana-util/artifacts
profiles:
  prod:
    url: https://grafana.example.com
    token_env: GRAFANA_PROD_TOKEN
```

Artifact-backed exports use this run layout:

```text
<artifact_root>/<profile-or-default>/runs/<run-id>/
<artifact_root>/<profile-or-default>/latest-run.json
```

Use `--run timestamp` to create a new timestamped export run, `--run-id nightly-2026-04-19` for a stable run name, and `--run latest` for later browse/list/review commands that should read the latest recorded run.

### Auth modes at a glance

`grafana-util` can read connection settings from direct flags, prompt-based input, environment variables, or a repo-local profile. Use the auth modes in this order:

**Direct Basic auth**

Best for quick local checks, bootstrap, and admin-only workflows.

```bash
# Run this example command.
grafana-util status live \
  --url http://localhost:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

**`config profile`**

Best for daily operator workflows and CI jobs once the connection is proven.

```bash
# Run this example command.
grafana-util status live \
  --profile prod \
  --output-format yaml
```

**Direct token**

Best for narrow API automation that stays inside one org or one scoped permission set.

```bash
# Run this example command.
grafana-util status overview live \
  --url http://localhost:3000 \
  --token "$GRAFANA_API_TOKEN" \
  --output-format yaml
```

Environment variables can supply the same auth without repeating sensitive values on every command:

- `GRAFANA_USERNAME`
- `GRAFANA_PASSWORD`
- `GRAFANA_API_TOKEN`

Explicit Basic credentials (including `--prompt-password`) take priority over
`GRAFANA_API_TOKEN`. When no credentials are specified, an environment token
takes priority over the environment username/password pair.

For repeatable work, prefer storing those references in a profile such as `password_env: GRAFANA_PROD_PASSWORD` or `token_env: GRAFANA_DEV_TOKEN` instead of repeating raw secrets on every command line.

### Start direct, then simplify

For a first run, the cleanest mental model is:

1. run one direct read-only command with `--url` plus either Basic auth or token auth
2. once that works, move the repeatable parts into a profile
3. keep using `config profile` for normal day-to-day work

### 1. Pick how you want to create profiles
```bash
# Create the profile config file in the current checkout.
grafana-util config profile init
```

Add `--overwrite` only when you intend to replace an existing `grafana-util.yaml`.

```bash
# Create a local dev profile and enter the password interactively.
grafana-util config profile add dev \
  --url http://127.0.0.1:3000 \
  --basic-user admin \
  --prompt-password
```

```bash
# Create a CI profile that reads its token from the environment.
grafana-util config profile add ci \
  --url https://grafana.example.com \
  --token-env GRAFANA_CI_TOKEN

```

```bash
# Print the fully annotated profile template for comparison.
grafana-util config profile example --mode full
```
`config profile init` creates a minimal starter `grafana-util.yaml`. `config profile add` can create a reusable Basic-auth or token-backed profile in one step, and `config profile example` prints a fully commented reference template that you can copy and edit.

If you are still proving basic connectivity, you can do that before any profile work:

```bash
# Before creating a profile, prove that the Grafana connection works.
grafana-util status live \
  --url http://localhost:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

Then translate that same connection into a reusable profile:

```bash
# Once the direct check works, turn the same connection into a dev profile.
grafana-util config profile add dev \
  --url http://127.0.0.1:3000 \
  --basic-user admin \
  --prompt-password
```

```bash
# Use that profile for the same read-only check next time.
grafana-util status live --profile dev --output-format yaml
```

By default, the config file lives next to your current checkout. If you point `GRAFANA_UTIL_CONFIG` somewhere else, the helper files follow that config directory:

| File | Default location | Purpose |
| :--- | :--- | :--- |
| `grafana-util.yaml` | current working directory, or the path given by `GRAFANA_UTIL_CONFIG` | repo-local profile definitions |
| `.grafana-util.secrets.yaml` | same directory as `grafana-util.yaml` | encrypted secret store used by `encrypted-file` mode |
| `.grafana-util.secrets.key` | same directory as `grafana-util.yaml` | local key file used by `encrypted-file` without a passphrase |

### 2. List the profiles in the config file
```bash
# List the profile names available in the current config file.
grafana-util config profile list
```
**Expected Output:**
```text
dev
prod
```
On a freshly initialized config, `config profile list` prints one discovered profile name per line.

Use the [config profile](../../commands/en/profile.md) command reference when you want the flag-by-flag auth rules.

### 3. Inspect one resolved profile
```bash
# Inspect the final resolved connection settings for the prod profile.
grafana-util config profile show --profile prod --output-format yaml
```
**Expected Output:**
```text
name: prod
source_path: grafana-util.yaml
profile:
  url: https://grafana.example.com
  username: admin
  password_env: GRAFANA_PROD_PASSWORD
  verify_ssl: true
```
Use `config profile` when you want to override the default-selection rules, and `yaml` when you want the resolved fields in a readable form.

---

## Step 3: First Read-Only Checks

Once a profile file exists, use read-only commands to confirm the current command shape before you touch live data.

### 1. Live Status Entry Point
```bash
# Check which read-only options status live supports.
grafana-util status live -h
```
**Expected Output:**
```text
Render live Grafana aggregation/read status. Optional staged files only add desired-vs-live context.

Usage: grafana-util status live [OPTIONS]

Options:
      --profile <PROFILE>
          Load connection defaults from the selected repo-local profile in grafana-util.yaml.
      --url <URL>
          Grafana base URL. Required unless supplied by --profile or GRAFANA_URL.
```
`status live` queries Grafana directly, and it now uses `--output-format` for format selection.

### 2. Overview Entry Point
```bash
# Inspect the human-oriented status overview entrypoint.
grafana-util status overview -h
```
**Expected Output:**
```text
Render a live overview by delegating to the shared status live path.

Examples:
  grafana-util status overview live --url http://localhost:3000 --basic-user admin --basic-password admin --output-format interactive
  grafana-util status overview live --url http://localhost:3000 --basic-user admin --basic-password admin --output-format yaml
```
`status overview live` is the human-oriented wrapper over the shared status live read path. Use `--output-format yaml` for a readable live summary and `--output-format interactive` for the TUI workbench.

### 3. Run the same read-only check in both common auth styles
```bash
# Use a profile for normal repeatable overview checks.
grafana-util status overview live --profile prod --output-format yaml
```

```bash
# Use direct Basic auth for bootstrap or break-glass checks.
grafana-util status overview live --url http://localhost:3000 --basic-user admin --prompt-password --output-format interactive
```
Use the profile form for normal repeatable work. Keep the direct Basic-auth form for bootstrap, break-glass access, or admin-only workflows when you are not ready to create a profile yet.

If your shell already exports auth variables, the same read can stay short without creating a profile first:

```bash
# If the shell already has credentials, run the same read through env vars.
export GRAFANA_USERNAME=admin
export GRAFANA_PASSWORD=admin
grafana-util status overview live --url http://localhost:3000 --output-format yaml
```

### 4. Know the common token limitation

Token auth can be enough for single-org read flows, but multi-org or admin-scoped operations often need a user session or Basic auth with broader Grafana privileges.

- `--all-orgs` inventory and export flows are safest with `config profile` backed by admin credentials or with direct Basic auth.
- Org, user, team, and service account management commonly needs admin-level credentials and may not work with a narrow API token.
- When a token cannot see all target orgs, the command output is limited by that token's scope even if the flags ask for a broader view.

---

## Interactive Mode (TUI)

`grafana-util dashboard browse` opens the live dashboard tree in a terminal UI. `status overview live --output-format interactive` opens the interactive overview mode.

---
[🏠 Home](index.md) | [➡️ Next: Architecture & Design](architecture.md)
