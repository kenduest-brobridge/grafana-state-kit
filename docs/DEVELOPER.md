# Developer Guide

This guide is the maintainer entry point for `grafana-state-kit`. It maps the repository layout, Rust module ownership, write-safety defaults, Grafana compatibility rules, validation targets, and Linux cross-build/packaging workflows.

The latest release is **v0.14.0**. This branch documents **v0.15.0** (unreleased). Check the installed CLI version before running an import.

## Start Here

Read in this order when onboarding or returning to the repository:

1. `README.md` — public product shape, install flow, and `v0.14.0` vs unreleased `v0.15.0` behavior differences
2. `docs/overview-rust.md` — Rust crate architecture, end-to-end dashboard import trace, and layer ownership ([Rust architecture map](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/overview-rust.md))
3. `docs/internal/maintainer-quickstart.md` — maintainer routing and daily entrypoints
4. `rust/src/cli/mod.rs` and `rust/src/cli/dispatch.rs` — public CLI topology, namespace wiring, and domain dispatch
5. `docs/internal/maintainer-role-map.md` and `docs/internal/contract-doc-map.md` — role-based routing and contract/policy document index
6. `Makefile` — repo-owned test, generated-docs, and build targets

## Repo Priorities

| Surface | Path | Status |
| --- | --- | --- |
| Primary CLI and domain logic | `rust/src/` | Maintained product surface |
| Legacy CLI | `python/grafana_utils/` | Legacy reference unless a task targets Python |
| Operator handbooks | `README.md`, `README.zh-TW.md`, `docs/user-guide/` | Canonical operator workflows |
| Command reference source | `docs/commands/` | Per-command syntax and flags |
| Derived docs | `docs/man/`, `docs/html/` | Generated artifacts only |

## Current Public CLI Shape

Maintained public namespaces:

- `grafana-util dashboard`
- `grafana-util datasource` (alias `ds`)
- `grafana-util alert`
- `grafana-util access`
- `grafana-util status`
- `grafana-util workspace`
- `grafana-util export`
- `grafana-util config`
- `grafana-util version` and `grafana-util completion`

### Help and Dispatch Verification

Start command-topology and help work in `rust/src/cli/mod.rs`, `rust/src/cli/dispatch.rs`, `rust/src/cli/help/routing.rs`, `rust/src/cli/help/grouped_specs.rs`, and `rust/src/cli/help/flat.rs`. Compare `--help-flat` against each parent help page, parse documented examples with `CliArgs::try_parse_from` (dashboard help can render domain examples before the public parser runs), and verify dispatch in `rust/src/cli/dispatch.rs`. See the [Rust architecture map](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/overview-rust.md) for the full execution trace.

### Write Safety and Recovery Defaults

- **Dashboard imports** require `--dry-run` to preview on v0.14.0, which uses `--replace-existing` for updates. On this branch, import and restore preview by default. `--yes` creates missing dashboards on import or updates existing dashboards on restore. `--overwrite` writes immediately on import. Use `--overwrite --dry-run` to preview updates.
- **Explicit write intent**: Never infer write intent from an omitted `--dry-run`. Test both the public parser (`CliArgs::try_parse_from`) and `cli/dispatch.rs` alongside internal domain handlers.
- **Dashboard and alert recovery**: Alert overwrites and restore writes require a fresh preview fingerprint. Dashboard fingerprints are optional. Both share the `--if-match @preview.json` reader (top-level `ifMatch` digest only). Resolve the source before picking an automatic backup location outside the indexed export, and publish private backups before overwriting. Alert restore skips missing resources and uses its own preview fingerprint. Classic alert replacements bind prepared payloads and live resources to the URL and organization, saving previous objects before the first write.
- **Datasource and access recovery**: Bind the optional preview digest to the input, scope, and visible live state, and keep secret values out of backups. Use `common::write_recovery_bundle` to create a private directory and verify each file before sending mutations, reporting origin and counts on stderr.
- **Point-in-time checks**: Preview digests cannot lock the destination or prevent concurrent edits after the final read, and Grafana can withhold secrets.

## Choose Your Lane

Actual module ownership under `rust/src/` and `docs/`:

| Area | Primary Ownership |
| --- | --- |
| CLI entry, parsing, help, completion, dispatch | `rust/src/bin/grafana-util.rs`, `rust/src/cli/mod.rs`, `rust/src/cli/dispatch.rs`, `rust/src/cli/help/`, `rust/src/cli/completion.rs` |
| Connection resolution, HTTP transport, Grafana API, shared primitives | `rust/src/commands/connection.rs`, `rust/src/grafana/http.rs`, `rust/src/grafana/api/`, `rust/src/common/` (`import_mode.rs`, `recovery.rs`, `artifact_workspace.rs`, `tui/shell.rs`) |
| Dashboard | `rust/src/commands/dashboard/` (`mod.rs`, `command_runner.rs`, `cli_defs.rs`, `import_policy.rs`, `import/`, `export.rs`, `export_batch.rs`, `inspect.rs`, `browse/`, `topology/`, `governance_gate.rs`) |
| Datasource | `rust/src/commands/datasource/` (`mod.rs`, `runtime.rs`, `cli/`, `export/`, `import/`, `diff/`, `plan/`, `mutation/`, `browse/`, `catalog/`) |
| Alert | `rust/src/commands/alert/` (`mod.rs`, `cli/`, `client.rs`, `export.rs`, `live.rs`, `diff.rs`, `import_diff.rs`, `sync.rs`) |
| Access | `rust/src/commands/access/` (`mod.rs`, `cli_defs.rs`, `dispatch.rs`, `user.rs`, `org.rs`, `team.rs`, `service_account.rs`, `recovery.rs`) |
| Status, overview, snapshot, generic resource reads | `rust/src/commands/status/`, `rust/src/commands/snapshot/`, `rust/src/commands/resource/` |
| Batch preview and apply (`workspace`) | `rust/src/commands/sync/` (`mod.rs`, `cli.rs`, `dispatch.rs`, `workbench.rs`, `staged_documents.rs`, `live.rs`, `transport/`) and `rust/src/commands/resource/import.rs` |
| Profiles and secret storage | `rust/src/commands/config/profile/` (`mod.rs`, `config.rs`, `secret_store.rs`, `artifacts.rs`), `docs/internal/profile-secret-storage-architecture.md` |
| Public handbooks and command docs | `README.md`, `README.zh-TW.md`, `docs/user-guide/`, `docs/commands/` |
| Generated HTML and manpages | `docs/internal/generated-docs-architecture.md`, `docs/internal/generated-docs-playbook.md`, `scripts/` |
| Contracts, packaging, and AI workflow | `docs/internal/contract-doc-map.md`, `Makefile`, `scripts/`, `rust/Cargo.toml`, `python/pyproject.toml`, `docs/internal/ai-workflow-note.md`, `docs/internal/ai-change-closure-rules.md` |

For role-based routing instead of subsystem routing, use `docs/internal/maintainer-role-map.md`.

## Documentation Boundaries

Keep the documentation families distinct:

- `README.md`, `README.zh-TW.md`, `docs/user-guide/` — workflow, intent, examples, and reading order
- `docs/commands/` — per-command reference content and exact syntax
- `docs/man/`, `docs/html/` — generated artifacts derived from canonical sources
- `docs/internal/*.md` — maintainer contracts, policy, architecture, and workflow notes
- `docs/internal/ai-status.md`, `docs/internal/ai-changes.md` — concise trace and history logs

Boundary rules and review checks live in `docs/internal/docs-architecture-guardrails.md`.

## Grafana Compatibility Contract

- **Compatibility floor**: **Grafana 12.0+**. Public workflows must remain usable on released Grafana 12 and 13 images; do not make a feature Grafana-13-only without a documented Grafana 12 replacement.
- **Discovery and failure semantics**: Use a dedicated discovery probe or the first optional collection request to establish API availability. A missing item can mean a create candidate, while a `404` on a continuation page is a failed read. Authentication and authorization failures, malformed responses, and server errors are operational failures and must not be silently downgraded to an unavailable capability.
- **Live compatibility matrix**: The maintained image matrix and operator version statement live in `Makefile` and `README.md`. Run `make test-grafana-compatibility-matrix` for Rust coverage on Grafana **12.0.10**, **12.4.18**, and **13.4.1**, plus Python datasource coverage on **12.0.10** and **13.4.1**. Supporting records live in `todo/2026-12-26-upstream-review.md`, the [cross-version replay report](https://github.com/kenduest-brobridge/grafana-state-kit/blob/dev/todo/2026-12-28-replay.md), and the [resource roadmap](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/todo/2026-12-26-resource-roadmap.md).
- **CI pins and API pagination details**:
  - Current-image CI jobs check the latest 100 GitHub releases for newer stable tags on the same major line without modifying pinned images.
  - When updating pins, review the version cases in `check_dashboard_share` and `check_resource_metadata`. The metadata check includes preferences v1, expecting a scoped list on `13.4.1` and HTTP `404` on `12.0.10` and `12.4.18`; a service account can return an empty list, so exercise named reads separately with a disposable user preference.
  - The Rust smoke test uses the executable reported by its Cargo build, including when `CARGO_TARGET_DIR` is set. Both smoke scripts report the image and health version before running workflows and clean up temporary data and Docker container IDs on exit (including when creation succeeds but startup fails); an occupied container name fails startup without removing the existing container.
  - Classic folder inventory walks each parent's children. Organization inventory uses zero-based pages, while search, teams, and service accounts start at one. Live status keeps readable domains and records failed alert reads and organization lookups in the affected domain's next actions.
- **Known upstream regression (13.2.0 / 13.2.1)**: Grafana **13.2.0** and **13.2.1** reproduce the [organization deletion regression](https://github.com/grafana/grafana/issues/127386). The smoke skips deletion-dependent organization recreation only when those exact patch versions return HTTP 500 with the expected JSON error; other versions, transport failures, malformed JSON, and other HTTP errors fail the smoke. Organization creation, export, diff, and existing-organization import remain covered. This exception applies only to the test fixture; the production CLI still propagates the server error.

## Validation Defaults

Prefer repo-owned commands over ad hoc one-offs.

Common entrypoints:

```bash
# Purpose: Common maintainer validation entrypoints.
make help
make test
make test-rust
make test-python
make man-check
make html-check
make quality-docs-surface
make quality-ai-workflow
```

For generated docs work:

```bash
# Purpose: Regenerate derived docs artifacts.
make man
make html
```

## macOS To Linux amd64 Builds

For macOS developers building the native Linux `amd64` Rust artifact without
Docker, prepare the user-global toolchain first:

```bash
# Purpose: Install the non-Docker Linux amd64 build tools on macOS.
brew install zig rustup
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
/opt/homebrew/opt/rustup/bin/rustup default stable
/opt/homebrew/opt/rustup/bin/rustup target add x86_64-unknown-linux-gnu
cargo install cargo-zigbuild
```

Homebrew `rustup` is keg-only because it conflicts with Homebrew `rust`. Put
`/opt/homebrew/opt/rustup/bin` before `/opt/homebrew/bin` when running cross
builds so `cargo` and `rustc` come from rustup. For future shells, add:

```bash
# Purpose: Prefer rustup-managed Rust commands for cross builds.
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
```

Then run:

```bash
# Purpose: Build the default Linux amd64 Rust artifact.
make build-rust-linux-amd64
```

The zig build script also prefers LLVM `llvm-ar` for Linux archives. If the
local zig path fails or you want an isolated toolchain, use the Docker fallback:

```bash
# Purpose: Build the Linux amd64 Rust artifact in Docker.
make build-rust-linux-amd64-docker
```

## Linux x86_64 RPM

With nFPM on PATH and the Linux amd64 build tools configured, build the RPM
from the repository root. The RPM version comes from `VERSION`.

```bash
# Build and package grafana-util for Linux x86_64.
make build-rpm
```

The package in `dist/rpm/` installs `/usr/local/bin/grafana-util` and
requires glibc 2.34 or later. On Rocky Linux 9, install it with DNF.
If you previously installed the binary with the shell installer at the
same path, the RPM takes over that file and removes it when uninstalled.

```bash
# Install the locally built RPM.
sudo dnf install "./dist/rpm/grafana-util-$(cat VERSION)-1.x86_64.rpm"
```

## Grafana App Platform boundaries

- Keep `/apis/<group>/<version>/namespaces/<namespace>/<plural>` construction,
  continue-token pagination, stable resource history selectors, and 404-only
  discovery semantics in `rust/src/grafana/api/app_platform.rs`.
- Dashboard and folder `auto` mode may fall back only on 404. Authentication,
  authorization, malformed payload, and server errors must remain visible.
- Notification and secret APIs are v1beta1 public-preview surfaces and require
  explicit selection. The generic resource command remains read-only.
- Never pass `secure-values.spec.value` to renderers, logs, artifacts, or tests;
  the resource runtime strips it defensively even though conforming Grafana 13
  responses do not return it.
- A Git Sync repo may use a `.git` file and root-level resource CRDs. Preserve
  `_folder.json` and README discovery as provenance, not dashboard payloads.

## Maintenance Rules

- Update Rust behavior and help text first; treat Python as legacy unless the
  task explicitly needs parity work there.
- Keep public CLI/docs routing in sync with
  `scripts/contracts/command-surface.json`.
- Keep generated docs derived from source; do not patch `docs/html/` or
  `docs/man/` directly.
- Keep facades thin: `cli/mod.rs`, `cli/dispatch.rs`, and domain `mod.rs` files
  should route and normalize without absorbing downstream contract logic.
- Keep handbook/manual content separate from per-command reference content.
- Keep comments high-signal: explain ownership, invariants, and non-obvious
  behavior rather than narrating control flow.

## When To Update Other Maintainer Docs

When making a meaningful architecture, contract, or workflow change:

- update the owning narrow spec or internal doc first
- update this guide only if maintainer entry routing, ownership, or build/validation defaults changed
- update `docs/internal/ai-status.md` and `docs/internal/ai-changes.md` only
  when the change warrants an audit trace

For the current summary/spec/trace split, start with
[`docs/internal/contract-doc-map.md`](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/internal/contract-doc-map.md).
