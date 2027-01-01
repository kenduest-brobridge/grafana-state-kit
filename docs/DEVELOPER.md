# Developer Guide

This page is the maintainer landing page for the repo.

Use it to orient quickly, decide which lane you are in, and jump to the
document or code surface that actually owns the change. Do not turn this file
into a second spec, a second quickstart, or a long policy dump.

## Start Here

If you just entered the repo:

1. `README.md`
   - public product shape and operator-facing entrypoints
2. `docs/internal/maintainer-quickstart.md`
   - first-entry maintainer routing
3. `rust/src/cli/mod.rs`
   - public CLI topology and namespace wiring
4. `docs/internal/maintainer-role-map.md`
   - routing by maintainer persona
5. `docs/internal/contract-doc-map.md`
   - where stable contracts and policy docs live
6. `Makefile`
   - supported validation and generation entrypoints

If you are returning to the repo after time away, start with
`docs/internal/maintainer-quickstart.md` first and treat this page as the short
map, not the full walkthrough.

## Repo Priorities

- maintained implementation surface:
  - `rust/src/`
- legacy reference surface:
  - `python/grafana_utils/`
- public operator docs:
  - `README.md`, `README.zh-TW.md`, `docs/user-guide/`
- command-reference source:
  - `docs/commands/`
- generated artifacts:
  - `docs/man/`, `docs/html/`

Rust is the supported product surface. Python is legacy reference material
unless the task explicitly targets the Python lane.

## Current Public CLI Shape

Treat these namespaces as the maintained public surface:

- `grafana-util dashboard`
- `grafana-util datasource` (alias `ds`)
- `grafana-util alert`
- `grafana-util access`
- `grafana-util status`
- `grafana-util workspace`
- `grafana-util export`
- `grafana-util config`
- `grafana-util version` and `grafana-util completion`

For command topology and help routing, start with `rust/src/cli/mod.rs`. For help
rendering, check `rust/src/cli/help/routing.rs` and `grouped_specs.rs`.
Compare `--help-flat` with each parent help page and parse the examples through
`CliArgs::try_parse_from`. Dashboard help can render domain examples before
the public parser runs. Verify dispatch in `rust/src/cli/dispatch.rs` too.
See the [Rust architecture map](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/overview-rust.md) for the complete flow.

Rust imports and restores preview by default. `--yes` executes the default action,
and `--overwrite` authorizes an import with updates unless `--dry-run` is set.
Reject the old spelling so a preview script cannot silently start writing.
For datasource and access updates, bind the optional preview digest to the
input, scope and visible live state. Keep secret values out of the backup.
Use `common::write_recovery_bundle` to create a private directory and verify
each file before sending mutations. Report the origin and counts on stderr.
The digest is a point-in-time check. It cannot lock the destination.
Test the public parser and dispatch as well
as the internal command. Do not infer write intent from a missing `--dry-run`.
For Classic alert replacements the preview binds the prepared payloads and
live resources to the URL and organization. Save the previous objects before
the first write. Grafana can withhold secrets and this check cannot prevent
concurrent edits after the final read.

Dashboard and alert import and restore share the `--if-match @preview.json`
reader. Only the top-level digest is reused. Resolve the source before picking
an automatic backup location outside the indexed export. Publish private
backups before overwriting. Alert restore skips missing resources and uses
its own preview fingerprint.

## Choose Your Lane

If the task is mostly:

- runtime behavior, flags, parser rules, help, or dispatch:
  - start with `rust/src/cli/mod.rs` and the owning Rust module under `rust/src/`
- dashboard behavior:
  - start with `rust/src/commands/dashboard/`
- datasource behavior:
  - start with `rust/src/commands/datasource/mod.rs`
- alert behavior:
  - start with `rust/src/commands/alert/mod.rs`
- access behavior:
  - start with `rust/src/commands/access/`
- status and inventory:
  - start with `rust/src/commands/status/`, `commands/snapshot/` or `commands/resource/` under `rust/src/`
- batch preview and apply:
  - start with `rust/src/commands/sync/` for the public `workspace` commands
- handbook or command docs:
  - start with `README.md`, `README.zh-TW.md`, `docs/user-guide/`, and `docs/commands/`
- generated HTML or manpages:
  - start with `docs/internal/generated-docs-architecture.md`,
    `docs/internal/generated-docs-playbook.md`, and the generator scripts under
    `scripts/`
- contract or schema meaning:
  - start with `docs/internal/contract-doc-map.md`
- secret storage or profile behavior:
  - start with `docs/internal/profile-secret-storage-architecture.md`
- build, packaging, install, or release workflow:
  - start with `Makefile`, `scripts/`, `rust/Cargo.toml`, and `python/pyproject.toml`
- AI-assisted maintainer workflow:
  - start with `docs/internal/ai-workflow-note.md` and
    `docs/internal/ai-change-closure-rules.md`

If you prefer role-based routing instead of subsystem routing, use
`docs/internal/maintainer-role-map.md`.

## Documentation Boundaries

Keep the doc families separate:

- `README.md`, `README.zh-TW.md`, `docs/user-guide/`
  - workflow, intent, examples, recommended reading order
- `docs/commands/`
  - per-command reference content and exact syntax
- `docs/man/`, `docs/html/`
  - generated artifacts, not primary source
- `docs/internal/*.md`
  - maintainer contracts, policy, architecture, and workflow notes
- `docs/internal/ai-status.md`, `docs/internal/ai-changes.md`
  - trace and condensed history, not long-form design docs

If a change starts crossing those boundaries, use
`docs/internal/docs-architecture-guardrails.md`.

## Grafana Compatibility Contract

The maintained compatibility floor is **Grafana 12.0+**. Public workflows must
remain usable on released Grafana 12 and 13 images; do not make a feature
Grafana-13-only without an explicitly documented replacement for Grafana 12.

Use a dedicated discovery probe or the first optional collection request to
establish API availability. A missing item can mean a create candidate. A 404
on a continuation page is a failed read. Authentication and authorization failures,
malformed responses, and server errors are operational failures and must not be
silently downgraded to an unavailable capability.

The maintained image matrix and the operator-facing version statement live in
the top-level `Makefile` and `README.md`; run the matching live targets when a
change crosses a Grafana API boundary.

Run `make test-grafana-compatibility-matrix` for Rust on Grafana 12.0.10,
12.4.18, and 13.4.1 plus Python datasource coverage on 12.0.10 and 13.4.1.
See `todo/2026-12-26-upstream-review.md` in the repository
for the tagged sources, additional 12.0.0 checks and resource discovery results.

The [cross-version replay report](https://github.com/kenduest-brobridge/grafana-state-kit/blob/dev/todo/2026-12-28-replay.md) records the tested restore paths and repeat-write behavior.

The current-image CI jobs check the latest 100 GitHub releases for newer stable
tags on the same major line. This reminder never changes an image. When updating
pins, review the version cases in `check_dashboard_share` and `check_resource_metadata`.
The metadata check includes preferences v1. It expects a scoped list on 13.4.1
and HTTP 404 on 12.0.10 and 12.4.18. A service account can return an empty
list. Exercise named reads separately with a disposable user preference.
The [resource roadmap](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/todo/2026-12-26-resource-roadmap.md) records metadata
projection, API choices and the single-dashboard sharing contract.
The Rust smoke uses the executable reported by its Cargo build, including when
`CARGO_TARGET_DIR` is set. Both smoke scripts clean their temporary data and
containers on exit and report the image and health version before workflows run.
Cleanup uses Docker's recorded container ID, including when container creation
succeeds but startup fails.
An occupied container name fails startup without removing the existing container.
Classic folder inventory walks each parent's children. Organization inventory
uses zero-based pages, while search, teams and service accounts start at one.
Live status keeps readable domains and records failed alert reads and organization
lookups in the affected domain's next actions.

Grafana 13.2.0 and 13.2.1 reproduce the known [organization deletion regression](https://github.com/grafana/grafana/issues/127386).
The smoke skips deletion-dependent organization recreation only when one of
those exact patches returns HTTP 500 with the expected JSON error. Other versions, transport
failures, malformed JSON, and other HTTP errors fail the smoke. Organization
creation, export, diff, and existing-organization import remain covered. This is
a test-fixture exception; the production CLI still propagates the server error.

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
  `docs/man/` as if they were canonical.
- Keep contract detail in the dedicated internal policy/spec docs, not here.
- Keep facades thin. `cli/mod.rs`, `cli/dispatch.rs` and domain `mod.rs` files should route and
  normalize, not absorb downstream contract logic.
- Keep handbook/manual content and command-reference content separate.
- Keep comments high-signal: explain ownership, invariants, and non-obvious
  behavior rather than narrating control flow.

## When To Update Other Maintainer Docs

When you make a meaningful architecture, contract, or workflow change:

- update the owning narrow spec or internal doc first
- update this page only if maintainer entry routing changed
- update `docs/internal/ai-status.md` and `docs/internal/ai-changes.md` only
  when the change is meaningful enough to trace

For the current summary/spec/trace split, start with
[`docs/internal/contract-doc-map.md`](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/internal/contract-doc-map.md).
