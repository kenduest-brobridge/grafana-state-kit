# ai-changes.md

Current AI change log only.
- Reorganized the Rust architecture map and bilingual handbooks around direct commands, preview and recovery. Clarified v0.14.0 dashboard import behavior separately from the development branch. No CLI behavior changed.
- Docs only, no product behavior change: registered `diff-json-contract` in the shared handbook navigation and regenerated the root manual's workflow/examples.
- Shared organization creation ID checks and strict Dashboard preflight parsing. Datasource previews check missing-org recovery and report planned creates or skips. Extracted Alert and Datasource preview rendering.
- Rejected redirected writes and unrelated datasource create responses. Kept import progress on receipt failures and resolved the Alert organization before creation. Routed datasource previews now share one organization inventory per plan.
- Grouped Status modules under their owner and shared the current-org reader. Separated Alert import planning from preview and execution. Incomplete required package-test counts now produce partial status when no blocker is known.
- Added Team recovery context and admin demotion previews, indexed multi-row team matches and routed staged checks through Sync exports. Dashboard live adapters now supply authoring requests.
- Separated team import phases, shared membership safeguards and checked write intent at import entry points. Moved staged artifacts under Status and guarded command HTTP dependencies.
- Shared import preview rules, isolated profile resolution and separated Access user batch planning, execution and reporting. Rejected ambiguous team identities and deferred missing dashboard directory creation until publication.
- Planned complete user imports before backup and narrowed live user rechecks. Dashboard export now checks paths through the same batch in preview and write modes.
- Introduced shared staged input paths independent of CLI arguments and checked direct relative paths against module ownership.
- Staged dashboard export files before publication with rollback on handled errors. Shared destination checks with preview, reused contact reads during live planning and unified workspace input selection.
- Separated configured artifact lookup from path resolution and grouped private status and datasource modules under their owners.
- Moved private CLI and inspection modules under their owners, shared artifact resolution and separated workspace input selection from status dispatch.
- Preflighted mixed native file collisions, made dashboard write intent independent of CLI normalization, reused alert preview reads and separated access user planning from execution.
- Added a validated dashboard import context and write gate, extracted Classic progress rendering, typed optional alert reads and corrected wrapped detail scroll limits.
- Shared connection resolution, dashboard import orchestration and viewport paging. Moved live status, sync and alert workflows out of the Grafana client layer.
- Updated terminal browsers and status overview with adaptive panes, read-only controls, cell-aware truncation and centered search.
- Moved creation journals out of temporary storage, paired intents and confirmations by operation, and added a route identifier for hidden URL paths.
- Added organization JSON previews, creation receipts and pre-write drift checks. Verify with scripts/test-rust-live-import-recovery.py.
- Added private recovery copies and optional preview fingerprints for datasource and access imports. Import summaries distinguish the remote destination from local output.
- Replaced the Rust replacement flag with `--overwrite` for direct writes. Use `--overwrite --dry-run` for previews. Restore still requires `--yes`.
- Added read-only recovery suggestions, mixed alert creation guidance, field-level contact comparisons and a final visible-state check before contact PUT.
- Guarded Classic contact point writes in alert import, restore and workspace live apply. Text diff now hides integration settings.
- Added create-only recovery for missing dashboards and alerts, scoped rule lookup reuse to previews, and aligned dashboard, alert and datasource diff exit codes.
- Dashboard directory diff shares import format detection. Restore reports a read-only import preview for missing dashboards and alerts.
- Added update-only alert restore, shared preview JSON fingerprint input, and automatic backup locations for dashboard and alert overwrites.
- Native v2 interactive imports write the selected subset. Routed Classic previews bind existing organizations to one fingerprint. Dashboard backups verify staged bytes before publication.
- Dashboard previews now include the available fingerprint in JSON. Overwrites warn once about missing protections. Interactive imports review mapped datasource references before writing.
- Aligned Rust import and restore confirmation, added Classic alert overwrite checks and backups, and split daily and full help for dashboard restore and alert import/diff.
- Shared the live alert comparison reader with direct diff and checked provisioning collection availability before interpreting missing rule or template details. Kept optional policy handling separate.
- Older entry moved to [release-0.14.0-trace-archive.md](archive/release-0.14.0-trace-archive.md).
- Older entry moved to [ai-changes-archive-2026-10-12.md](archive/ai-changes-archive-2026-10-12.md).
- Older entries moved to [ai-changes-archive-2026-10-11.md](archive/ai-changes-archive-2026-10-11.md).
- Older entries moved to [ai-changes-archive-2026-12-26.md](archive/ai-changes-archive-2026-12-26.md).

## Dashboard backup integrity

- Separated dashboard diff failures from completed comparisons, added early guidance for interactive mapping conflicts and checked the selected organization during scoped import and recovery.

- Covered quoted recovery profiles across Classic, v2 and org routing, empty inventory diagnostics in preview and apply, and mixed backup selection hints on stderr.

- Added a preview-first backup restore shortcut, explicit format reporting, offline folder placement hints and compact history restore help.

- Aligned single-file diff and automatic routing with import, including native v2 datasource mapping. Added guarded preview commands and stderr warnings after plaintext profile writes.

- Added single-dashboard import, native v2 comparison, terminal selection with backups and pre-write snapshots for existing Classic organizations. New prompted profiles in a terminal offer encrypted storage first. Existing profile replacements and unattended defaults are unchanged.

- Added compact dashboard help and complete option references, corrected restore confirmation guidance, and documented plaintext profile storage. Backup recovery hints retain explicit organization or native namespace without echoing credentials.

- Preserved empty organizations in aggregate exports and checked counts before routed imports. Empty native lanes require matching indexes and metadata. Stable v1 remains archive-only.

- Added guarded pre-write snapshots for dashboard imports. Checked empty Classic manifests and protected per-file export replacement against partial writes and final flush failures.

- Bound optional dashboard overwrite checks to the previewed inputs and live revisions. Classic pins the source documents during guarded apply. History restore rejects stale current revisions, invalid live identities and contradictory history responses.

- Removed silent v2 path deduplication and partial replay of incomplete combined indexes. Kept standalone directory discovery and older entries without UIDs.

- Protected inventory filenames and revision files during export. Added regressions for conflicting paths, incorrect response UIDs and failed history replacement.
- Validated Classic folder metadata and index entries, live restore folder identity and native v2 metadata before use. Reused dashboard discovery for older exports with reserved filenames.

## Dashboard comparison, live status and rate limits

- Corrected fixed `DS_` datasource checks, preserved scoped user read errors, and distinguished missing alert APIs from empty results.
- Moved 429 handling into the shared client to avoid nested retries in dashboard summary.
- Shared fixed UID mapping between Classic import and diff. Dashboard and history comparisons now honor unified diff context in text and JSON.

## CLI help and artifact inputs

- Wired the documented `dashboard clone-folder` into unified dispatch and shared the artifact path parser between dashboard and access. Added coverage for public help, usage, expanded domain help and local imports. Updated the architecture map and bilingual examples.

## 2026-12-27 - Grafana compatibility review

- Added repeatable `dashboard import --map-datasource OLD=NEW` and `dashboard diff --ignore-version`. Classic updates skip unchanged targets after ownership and identity checks. Legacy `[[ds]]` stays dynamic. Classic preview collects independent dependency issues, while v2 panel plugin warnings go to stderr.

- Limited unindexed v2 auto-import to the selected directory, checked alert index identities and sanitized transport URLs. Workspace dashboard writes drop source revisions. Existing alert annotations or routing recorded in the plan prevent a replacement from clearing them.

- Excluded structural rows from Classic plugin requirements while checking nested panels. Missing plugins name the dashboard and plugin. Classic replacement now sends the target revision with forced overwrite disabled.

- Protected Classic creates against matching backup versions, rechecked interactive import targets and made history restore conditional on the live revision. Added datasource and folder identity checks and limited live report diagnostics.

- Verified Classic overwrite targets by UID even on a search miss. Native v2 now checks legacy repository and manager annotations and validates update versions in preview. Added opt-in ownership and repository sync summaries.

- Added shared batch failure reporting and tested selective recovery from prior exports. Native v2 retains its own partial apply report.

- Added native dashboard dependency checks, library panel verification, and a preflight guard for the unbundled empty receiver on older Grafana targets.
- Fixed trailing text after successful alert and datasource JSON diffs. The binary tests parse all stdout as one document.

- Added shared datasource UID and type checks, indexed folder restoration with conflict detection, relative export relocation, and item versus collection 404 tests for resource lookup.

- Added preferences list/get with minimal identity fields. Relative alert export paths now resolve from the selected root when the working directory changes. Dashboard indexes handle export roots named after a format.

- Scoped live counts and freshness to requested checks. Missing workspace previews now identify the selected file and how to regenerate it.

- Staged dashboard status preserves mixed and scan-unused datasource findings as warnings, including per-item sources.

- Rust status accepts standalone alerts and optional panel links. Routing visibility is advisory. Removed unused-template, mute-timing and zero-default warnings from live and staged inventories.

- Added positional dashboard GET with JSON on stdout and file collision checks before fetching. Dashboard and alert diff/import now resolve indexed export directories and reject mismatched inventories.

- Added dashboard checks for redacted summaries, nested Classic prompts and external v2 query labels. Shared exclusive file creation across JSON and YAML exports. Grouped policy and CI help under Advanced.

- Added direct paths and JSON dry-run output across three resource families, alert list and status resource summary shortcuts, and shared exclusive plan saving. Kept legacy flags and explicit write controls.

- Added guarded single-resource import and recovery. Workspace preview can save JSON separately from terminal output. Live apply accepts an explicit plan and rejects ambiguous automatic selection.

- Added redacted resource inventories and offline comparison. Failed reads retain no partial items. Missing names require explicit visibility confirmation for deletion classification.

- Tightened workspace preflight, datasource identity checks, alert artifact handling, history parsing, paged inventory and credential display.
- Updated the [live matrix](../../todo/2026-12-26-upstream-review.md), removed cleanup by name, added release advisories, four read-only resource kinds and single-dashboard Classic and v2 sharing.

## 2026-11-12 - Release 0.14.0 and RPM packaging

- Added `make build-rpm` and an nFPM manifest for the Linux x86_64 binary at
  `/usr/local/bin/grafana-util`.
- Updated the macOS release runner and aligned installer tests and command
  examples with the release configuration.

## 2026-10-12 - Development follow-through

- Summary: Restore all 51 useful dormant Dashboard cases under current domain
  owners; remove their obsolete router and adapt/strengthen fixtures and assertions.
- Runtime: Add fresh baseline reads before any controlled Alert write, truthful
  completed/failed/not-attempted results with failure exit status, three bounded
  dashboard API read probes, opt-in native-v2 metadata portability and Playlist
  v1 list/get/describe through existing read-only resource primitives.
- Contracts: Preserve default archival export, opaque `spec`, ownership guards,
  explicit namespace and destructive approval. Keep unsupported/unauthorized,
  malformed-response and transport/server failures distinct.
- Verification: `todo/2026-10-12-development-follow-through.md` records the final
  combined checks and live evidence. Physical TUI and OS keyring sessions are
  separate acceptance boundaries.
- Risk: Alert drift checks reduce stale-review writes but cannot supply atomic
  server transactions. Portable export does not remap datasource/folder identity
  or bypass managed-resource protections. No push or deployment.

## 2026-10-11 - Deep project review and maintainability convergence

- Summary: Restore fail-closed dashboard folder/ownership guards, explicit Basic
  auth precedence, strict HTTP success and JSON overwrite checks; encode dynamic
  Grafana routes and preserve team-admin roles, new-org dry-runs, prune intents,
  explicit package inputs, and dashboard folder/ownership evidence through sync.
- Workflow: Preflight all effective controlled alert mutations; honor routed
  datasource dry-runs and workspace review/output/live-availability options,
  and preserve significant whitespace in resolved datasource credentials.
- Convergence: Replace unused import lookup traits/adapters with existing calls,
  reuse domain connection builders, retire the unwired test-only root preflight,
  and remove 16 exact duplicate tests while retaining contract coverage.
  Restore three unique dormant Classic interactive review tests to active
  execution; record the remaining 51 dormant cases rather than deleting them.
- Secrets: Authenticate existing encrypted entries before writes; reject missing
  or wrong keys and malformed versions/nonces/salts; enable Linux Secret Service
  instead of the default mock backend. No encrypted format migration.
- Tests: Regression and integration evidence is tracked in
  `todo/2026-10-11-deep-project-review.md`.
- Impact/Risk: Tightens existing safety contracts without new CLI paths; Linux
  OS storage requires a real Secret Service session, and corrupted encrypted
  stores must be restored rather than overwritten with another key.

- Older entries moved to [`ai-changes-archive-2026-09-05.md`](archive/ai-changes-archive-2026-09-05.md).
- Older entries moved to [`ai-changes-archive-2026-09-10.md`](archive/ai-changes-archive-2026-09-10.md).

## 2026-09-10 - Grafana 13.2.1 compatibility verification
- Summary: Pin maintained 13.x Make/CI/smoke lanes to 13.2.1 and allow the independently reproduced org-delete fixture exception for that exact patch.
- Tests: Add strict version/status/JSON exception cases, query/adhoc/groupby export/import payload coverage, nested native-v2 spec preservation, and 403 propagation without retry or provenance bypass.
- Impact: Grafana 12 compatibility and production API routing remain unchanged; no new beta or prompt-import capability is introduced.
- Rollback/Risk: Low; test scripts, regression coverage and documentation only. Unknown versions and nonmatching failures remain fatal. See `todo/2026-09-10-upstream-stable-review.md` for current verification evidence.

## 2026-09-05 - Grafana 12 compatibility and screenshot retirement
- Summary: Removed the dashboard screenshot command and browser/Pillow release dependencies from Rust and Python, migrated maintained datasource writes to `/api/datasources/uid/{uid}`, and added pinned Grafana 12.0.10, 12.4.9, and 13.2.0 smoke lanes in Make and CI.
- Review fixes: Select the executable from Cargo build artifacts; clean temporary resources on exit using Docker's recorded container ID even after startup failure; require the recorded 13.2.0 HTTP 500 JSON error before skipping only deletion-dependent org steps; fix Python quality formatting and document the verification boundary.
- Tests: targeted and full Rust/Python suites; generated man/HTML and docs-surface checks; live Rust 12.0.10/12.4.9/13.2.0 and Python datasource 12.0.10/13.2.0 smoke lanes.
- Impact: The ordinary CLI contract is Grafana 12.0+; optional capabilities remain 404-only discovery. Screenshot automation is no longer a supported public surface, and datasource update/delete/import/sync/browse writes have no numeric-ID fallback.
- Rollback/Risk: Medium; screenshot command removal is intentionally breaking, while UID routing targets Grafana's stable datasource API. Grafana 13.2.0 org deletion is skipped only for affected test fixtures because the upstream server returns 500.
- Follow-up: Re-enable the Grafana 13 missing-org and access-org-replay smoke cases when the upstream organization deletion regression is fixed.

- Older detailed history moved to [`archive/ai-changes-archive-2026-03-24.md`](docs/internal/archive/ai-changes-archive-2026-03-24.md).
- Detailed 2026-03-27 entries moved to [`archive/ai-changes-archive-2026-03-27.md`](docs/internal/archive/ai-changes-archive-2026-03-27.md).
- Detailed 2026-03-28 task notes were condensed into [`archive/ai-changes-archive-2026-03-28.md`](docs/internal/archive/ai-changes-archive-2026-03-28.md).
- Detailed 2026-03-29 through 2026-03-31 entries moved to [`archive/ai-changes-archive-2026-03-31.md`](docs/internal/archive/ai-changes-archive-2026-03-31.md).
- Detailed 2026-04-01 through 2026-04-12 entries moved to [`archive/ai-changes-archive-2026-04-12.md`](docs/internal/archive/ai-changes-archive-2026-04-12.md).
- Keep this file limited to the latest active architecture and maintenance changes.
- Older entries moved to [`ai-changes-archive-2026-04-13.md`](docs/internal/archive/ai-changes-archive-2026-04-13.md).
- Older entries moved to [`ai-changes-archive-2026-04-14.md`](docs/internal/archive/ai-changes-archive-2026-04-14.md).
- Older entries moved to [`ai-changes-archive-2026-04-15.md`](docs/internal/archive/ai-changes-archive-2026-04-15.md).
- Older entries moved to [`ai-changes-archive-2026-04-16.md`](docs/internal/archive/ai-changes-archive-2026-04-16.md).
- Older entries moved to [`ai-changes-archive-2026-04-17.md`](docs/internal/archive/ai-changes-archive-2026-04-17.md).
- Older entries moved to [`ai-changes-archive-2026-04-18.md`](docs/internal/archive/ai-changes-archive-2026-04-18.md).
- Older entries moved to [`ai-changes-archive-2026-04-19.md`](docs/internal/archive/ai-changes-archive-2026-04-19.md).
- Older entries moved to [`ai-changes-archive-2026-04-20.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-04-20.md).
- Older entries moved to [`ai-changes-archive-2026-04-26.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-04-26.md).
- Older entries moved to [`ai-changes-archive-2026-04-27.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-04-27.md).
- Older entries moved to [`ai-changes-archive-2026-04-28.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-04-28.md).
- Older entries moved to [`ai-changes-archive-2026-05-02.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-05-02.md).
- Older entries moved to [`ai-changes-archive-2026-05-14.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-05-14.md).
- Older entries moved to [`ai-changes-archive-2026-05-16.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-05-16.md).
- Older entries moved to [`ai-changes-archive-2026-05-25.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-05-25.md).
- Older entries moved to [`ai-changes-archive-2026-05-28.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-05-28.md).
- Older entries moved to [`ai-changes-archive-2026-06-11.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-changes-archive-2026-06-11.md).
- Older entries moved to [`ai-changes-archive-2026-07-12.md`](/Users/ken/work/grafana-utils/.worktrees/grafana13-all-improvements/docs/internal/archive/ai-changes-archive-2026-07-12.md).
- Older entries moved to [`ai-changes-archive-2026-07-17.md`](archive/ai-changes-archive-2026-07-17.md).

## 2026-07-17 - Dashboard schema v2 resource import
- Summary: Added explicit `dashboard import --input-format resource-v2` support, then review-fixed production dispatch, response identity validation, output-column isolation, structured JSON summaries, path containment, interactive cancellation and redaction, unknown ownership protection, server-owned label stripping, dry-run output-selector enforcement, failure redaction, and Grafana-added schema-default comparison.
- Tests: focused resource-v2 import/API/interactive/render/apply suites; production-client HTTP regression; live Grafana 13.1 create/no-change/update/cleanup; full Rust TUI suite; docs/contracts/generated-output checks.
- Impact: Resource-v2 import uses only the namespaced `/apis` v2 endpoint, never converts or falls back to classic import, rejects malformed identities and escaped sources, supports review-first create/update reconciliation, and retains Git Sync/file-provisioning ownership protection.
- Rollback/Risk: Medium; the lane is opt-in and single-namespace, rejects incompatible classic org/folder/schema flags, and requires explicit update permission through `--replace-existing`.
- Follow-up: Add multi-namespace routing or automatic folder-resource creation only after live acceptance evidence establishes their contracts.

## 2026-06-11 - Shared browser detail and test split
- Summary: Moved shared browser detail projection helpers into common/browser/detail.rs and session behavior tests into common/browser/session_tests.rs while preserving the crate::interactive_browser helper surface.
- Tests: cargo test --quiet browser_ --features tui; make quality-rust; make quality-architecture; cargo check --quiet --no-default-features --all-targets; python3 scripts/tui_inventory_report.py --json; make quality-ai-workflow
- Impact: `common/browser/session.rs` is now below the architecture warning threshold and `make quality-architecture` reports no warnings. Public CLI paths, help text, generated docs, and shared browser behavior are unchanged.
- Rollback/Risk: Low; this is a structural move of existing helper/test code with re-exports preserving downstream call sites.
- Follow-up: Keep future shared browser work split between detail projection, tests, and runtime/session responsibilities.

## 2026-06-11 - Review contract test split
- Summary: Moved shared review contract inline tests into a file-backed test module while keeping production contract constants, action projection helpers, and envelope builders in review_contract.rs.
- Tests: cargo test --quiet review_contract; make quality-rust; make quality-architecture; cargo check --quiet --no-default-features --all-targets; python3 scripts/tui_inventory_report.py --json; make quality-ai-workflow
- Impact: `review_contract.rs` is now below the architecture warning threshold, reducing the warning list from two files to one without changing public CLI paths, help text, generated docs, or review projection behavior.
- Rollback/Risk: Low; this is a test-module move with the same private-helper coverage and no production behavior changes.
- Follow-up: Continue reducing the remaining shared warning-threshold file: shared browser session.

## 2026-07-12 - Grafana 13 App Platform integration
- Summary: Added the shared namespaced App Platform transport and integrated dashboard v2 export/history, generic resource inspection, public-preview notification/secret metadata, and Grafana 13.1 Git Sync root discovery.
- Tests: focused App Platform, dashboard, resource, parser, redaction, source-loader, and workspace-discovery suites; broad verification recorded in the owning todo.
- Impact: Operators can preserve native v1/v2 dashboard envelopes, inspect stable and preview resources with explicit maturity boundaries, and review current Git Sync repository layouts without bypassing source ownership.
- Rollback/Risk: Medium; new paths are opt-in or read-only, auto fallback is restricted to 404, and classic export/history remain the defaults.
- Follow-up: Keep beta resources explicit until Grafana promotes their API versions.
