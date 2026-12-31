# Overview Architecture

Maintainer note for `grafana-util status overview` and the legacy `overview`
root.

This file is the source of truth for the Rust `overview` design intent:
- which module owns which responsibility
- how data moves from staged artifacts to output
- how to extend the system without turning it into AI-shaped sprawl

`status overview` is the current shipped owner of staged-artifact aggregation
and document projection. The legacy `overview` root is now just a compatibility
and migration reference. The broader shared `status` contract is described in
the internal `project-status` architecture notes and should be treated as
shared architecture, not as a second overview-owned product surface.

It is not an operator guide. Keep command examples and user-facing behavior in
`README.md` and the user guides.

## Purpose

`grafana-util status overview` is a staged-artifact aggregator with one thin
live entrypoint.

It does not fetch live state by default, and it should not invent a second
parallel analysis pipeline. Its job is to:
- load already-staged export or preflight artifacts
- assemble one stable overview document
- project that document into text, JSON, and interactive views
- embed the shared staged `projectStatus` result for cross-domain triage
- optionally hand live reads through to the shared `status live` path without
  owning live derivation

The maintained mental model is:

`OverviewArgs -> StagedInputs -> artifacts -> overview document -> text/json/tui`

That single path should stay easy to trace in code.

## Module Boundaries

- `rust/src/commands/status/overview/mod.rs`
  - Owns CLI args, stable top-level types, thin wrappers, and output-mode dispatch.
  - This is the entrypoint and orchestration layer.
  - It should stay readable from top to bottom.

- `rust/src/commands/status/staged_artifacts.rs`
  - Owns staged input loading, validation, and `OverviewArtifact` construction.
  - This is where new artifact kinds or new input sources should be added first.

- `rust/src/commands/status/overview/document.rs`
  - Owns `OverviewDocument` assembly and text rendering.
  - It consumes the shared staged project-status builder rather than owning status derivation itself.

- `rust/src/commands/status/overview/sections.rs`
  - Owns section, view, and item projection for JSON/TUI consumers.
  - This is a presentation-model layer, not an input-loading layer.

- `rust/src/commands/status/staged_support.rs`
  - Owns shared JSON/file helpers and common normalization helpers used by sibling modules.
  - Keep this low-level and boring.

- `rust/src/commands/status/overview/tui.rs`
  - Owns interactive browsing only.
  - It must not become the owner of contract logic, staged interpretation, or document mutation.

## Data Flow

The intended flow is linear:

1. `OverviewArgs`
2. `build_overview_artifacts` converts paths to `StagedInputs` and calls `build_staged_artifacts`. Status and workspace can supply the same paths without constructing overview CLI arguments.
3. `build_overview_document`
4. `render_overview_text` or JSON serialization or TUI

For the live convenience entrypoint, the intended flow is also linear:

1. `OverviewLiveArgs`
2. `run_project_status_live`
3. shared live-status text / JSON / TUI

Important design rule:
- summary fields, `projectStatus`, and section/view projections are derived from staged artifacts
- renderers should display the document, not reinterpret the source artifacts
- TUI should browse the document, not rebuild it

Current stable artifact families are:
- dashboard export
- datasource export
- alert export
- access export bundles
- change summary, backed by staged `sync` artifact kinds
- bundle preflight
- promotion preflight

Those artifact summaries are the traceable contract surface. If a domain status
changes, maintainers should be able to point at the staged summary keys or
explicit blocker rows that caused it.

## Extension Rules

- Add or change staged input loading in `overview_artifacts.rs` first.
- Add or change cross-domain status derivation in `overview_document.rs`.
- Add or change visible section/view projection in `overview_sections.rs`.
- Keep schema additions additive unless a documented migration is required.
- Keep `projectStatus` conservative and source-attributable.
- Prefer explicit summary keys or explicit blocker rows over inferred heuristics.
- If a field is for maintainers, prefer metadata like `reasonCode`, `sourceKinds`, and `signalKeys` over free-form prose.

When adding a new domain or artifact:
1. add the artifact loader
2. add document-level summary or status derivation
3. add section/view projection if the domain needs workbench support
4. update focused tests in `rust/src/commands/status/overview/tests.rs`

## Anti-Patterns To Avoid

- Do not split modules just because a file is large.
  - Split only when the boundary matches a stable responsibility in the data flow.

- Do not put file loading or validation into `overview_document.rs` or `overview_tui.rs`.

- Do not let the TUI own schema or staged contract logic.

- Do not introduce hidden cross-module state, callback-style orchestration, or ad hoc parsing in render paths.

- Do not create many tiny helper modules with unclear ownership.
  - The goal is maintainable boundaries, not maximal fragmentation.

- Do not weaken the artifact-kind whitelist or stable JSON shape without updating downstream tests and maintainer docs in the same change.

## Maintenance Intent

The overview stack is intentionally split for long-term maintenance, not for
cosmetic modularity.

The design goal is:
- a maintainer can start in `overview.rs`
- follow one clear call path
- find loading, document derivation, and projection logic in predictable places
- understand why the system emitted a given status without reverse-engineering AI-generated indirection

If a change makes that harder, the change is probably wrong even if the code
still compiles.
