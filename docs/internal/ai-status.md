# ai-status.md

Current AI-maintained status only.
- Follow the Dashboard import trace in `docs/overview-rust.md` for dispatch, format selection, write guards and recovery. The operator handbook covers the same decisions from the CLI.
- Docs only, no product behavior change: `diff-json-contract` is registered in the shared handbook navigation, and the root manual's workflow/examples were regenerated.
- Compare datasource export identity with the verified review organization. Reject missing-org recovery before creation and confirm only consistent positive organization IDs in the journal.
- Never follow write redirects. Verify the returned datasource UID before acknowledging creation. Preserve acknowledged writes in journal errors and record the actual Alert organization.
- Keep the Status contract and staged builders independent of CLI parsing. Read datasource status through its domain exports. In package-test status, preserve explicit blockers and distinguish incomplete required counts from zero.
- Keep Team lookup indexes local to one inventory. Verify live state after interrupted writes before using a backup or creation journal. Dashboard authoring receives fetch and publish callbacks from live adapters.
- Keep staged loading independent of Overview presentation. Only transport code should construct HTTP clients. Validate write intent before reading Access and Alert import bundles, including calls that skip CLI parsing.
- Resolve profiles in commands/connection.rs. Keep Grafana clients independent of profile configuration. Access team writes require exact spelling and reject case collisions. Keep removal approval separate from overwrite.
- Build all user plans before backup. Keep fresh identity checks for each write, including independent login and email matches. Preserve full checks for missing targets.
- Explicit workspace sources take precedence over competing discoveries. Share contact inventory only during one planning pass and recheck each write. Access user writes must recheck the planned target and report unconfirmed permission changes after creation.
- ExportBatch prepares dashboard files before replacing them and rolls back handled publication failures. Forced termination during publication can still leave a mixed directory.
- Dashboard Classic and V2 writes require LiveImport. Keep the original input path for single-file output and recovery. Recheck wrapped detail scrolling when upgrading Ratatui.
- Keep command workflows outside Grafana API clients. Run `cargo test --test architecture` in `rust/` to check direct imports.
- Browser layouts use the shared TUI shell. Check narrow and wide frames, focus, local read-only and modal key labels when changing browser actions.
- Organization overwrite previews support JSON and @FILE. Imports sync creation intents and acknowledgments to a private journal under the user state directory. Unconfirmed requests need live readback. Use scripts/test-rust-live-create-interruption.py and scripts/test-rust-live-import-recovery.py.
- Datasource and access imports save matched targets before overwrite. Re-import with the original scope to recover visible state. Verify with scripts/test-rust-live-import-recovery.py and the access and restore scopes in scripts/test-rust-live-grafana.sh.
- Use scripts/test-rust-live-interruption.py and scripts/test-rust-live-alert-recovery.py for isolated batch fault injection. Readback determines whether a disconnected request landed.
- Classic contact point updates retain matching masked secrets on the target. A masked value cannot provision a new secret or recover an earlier one.
- Use import --missing-only to create absent supported objects. Restore skips missing objects. RUST_LIVE_SCOPE=restore checks both paths and rejected writes.
- Dashboard diff and import default to auto detection. Pin raw on both to compare Classic in mixed backups. Restore remains update-only.
- Rust imports and restores preview by default. `--yes` executes the default action. Import `--overwrite` writes unless paired with `--dry-run`. Dashboard and alert overwrites automatically back up existing targets. Alert replacements require the preview fingerprint. Native `workspace import-resource` uses `--yes` instead of `--apply`.
- Legacy rule and template item 404s need a valid collection before reporting absence. Native rule imports use complete objects. Notification resources remain read-only on the App Platform path.
- Older entry moved to [release-0.14.0-trace-archive.md](archive/release-0.14.0-trace-archive.md).
- Older entry moved to [ai-status-archive-2026-10-12.md](archive/ai-status-archive-2026-10-12.md).
- Older entries moved to [ai-status-archive-2026-10-11.md](archive/ai-status-archive-2026-10-11.md).
- Older entries moved to [ai-status-archive-2026-12-26.md](archive/ai-status-archive-2026-12-26.md).

## Dashboard backup integrity

- Dashboard diff exits 0 for matches, 1 for reported differences and 2 for errors. Explicit and routed imports verify the selected Grafana organization before scoped dashboard access.

- Recovery previews retain explicit profiles. Required folder inventory distinguishes empty from missing. Mixed backup hints explain how to match formats while keeping directory diff on raw and import on auto by default.

- The unified `dashboard restore` route uses update-only import and defaults to a preview. Explicit namespace selection pins native v2. Classic create previews use the optional local index for folder guidance without extra API calls.

- Diff keeps raw directory defaults and offers explicit auto routing. Overwrite hints use original typed import options and omit connection secrets. Plaintext profile warnings leave stdout and script defaults unchanged.

- Dashboard export, import and diff default to daily help. Use `--help-full` on these commands to inspect every option. Published backups print a recovery preview on stderr. Use the original connection and organization.

- Classic and native v2 support single-file replay and interactive backups. Classic routed backups stage existing organizations before writes and skip empty organizations. Native v2 diff uses the target namespace directly. Recovery is manual.

- Non-interactive Classic overwrites across existing organizations and single-namespace v2 overwrites can use the JSON `ifMatch` or stderr preview fingerprint with `--if-match`. Classic resolves an implicit org via GET /api/org. History restore accepts `--if-current-version`. Neither guard provides batch rollback.

- Combined import checks indexed paths and declared UIDs before replay. Auto checks all indexed dashboard lanes. Explicit v2 checks only its own lane.

- Classic checks export paths before writing dashboards. Resource lanes check each destination as resources are decoded. History replacement is atomic per file. Use a fresh directory for a complete snapshot.
- Classic, automatic and v2 import share file discovery. The top-level history archive remains separate from Grafana folders named `history` inside dashboard lanes.

## Dashboard comparison, live status and rate limits

- The shared HTTP client retries bodyless GET requests on 429 up to three attempts total. Single-attempt clients and mutations bypass this rate-limit policy.
- Access live falls back to global users only on 404. Missing alert rule APIs produce partial status.
- Classic diff accepts explicit import datasource mappings. Comparison stays read-only. Import preview checks target availability.

## CLI help and artifact inputs

- Unified help lists the public command tree and global config option. Folder cloning uses the existing dashboard runner. Access imports accept workspace selectors without an explicit directory.

## 2026-12-27 - Grafana compatibility review

- Dashboard imports can explicitly map fixed datasource UIDs within one organization. Classic updates skip matching content and folder. Diff stays revision-sensitive by default. Preview groups dependency failures across Classic dashboards. Native v2 checks published panel plugin IDs on a best-effort basis.

- Full alert exports require matching indexed identities. Native single-resource writes need both a matching object response and a matching readback. Classic folder matching reads the source index independently of folder creation.

- Classic import and preview share panel plugin validation. Classic updates use the current target revision, including noninteractive imports.

- Import and restore checks apply within one invocation. Separate dry runs do not establish a cross-command lock. Live reports keep HTTP codes and omit server error bodies.

- Dashboard ownership summaries omit raw provenance values. Repository sync queries use only provisioning v1beta1 Repository status. No job history, repository mutations or background probes.

- Classic dashboard, datasource and alert import failures report acknowledged writes on stderr. Read back the interrupted item before recovery.

- Native v2 checks fixed DataQuery sources in the current organization before create or update. Classic and v2 require readable referenced library panels. Rules-only imports use raw/rules and skip notification policy checks.

- Classic preview checks explicit datasource UIDs against the destination. Keep candidate matching advisory. Raw folder membership uses the export index with `--ensure-folders`. Dashboard and folder auto lookup verifies collection availability after a missing item.

- Preferences use v1 metadata reads only. Keep the snapshot and import lists separate from read-only kinds. Treat object names as potentially identifying.

- Live scope is four core domains plus each workflow with explicit input. CI consumers should verify required domain IDs. Staged scope stays fixed.

- Readiness covers inventory. Keep notification delivery checks separate. Alert API errors take precedence over empty counts. Preserve report fields and write checks.

- Engineer CLI checks cover single-org export directories, explicit raw paths, and draft retrieval. Inventory checks compare paths, not file contents. Keep explicit raw input for intentionally selected subsets.

- Keep Grafana share files in their original format. Restore checks rely on recognized content, not filenames. Keep plans and private recovery copies separate from ordinary export writers.

- Keep PATH and legacy input flags mutually exclusive for dashboard, datasource and alert diff/import. Alert plan saves a new JSON file on request. The alert preview abbreviation still means preview-route. Resource summary files cannot be restored.

- Use workspace import-resource for one native document. Keep status exports read-only. Preview is the default and a prior fingerprint is optional.

- Resource review JSON is read-only. Keep the allowlist, source scope and indeterminate diff states separate from import artifacts.

- Matrix pins are 12.0.10, 12.4.18 and 13.4.1. The [review](../../todo/2026-12-26-upstream-review.md) separates runtime coverage from source checks.
- Follow the [resource roadmap](../../todo/2026-12-26-resource-roadmap.md) for metadata-only reads and dashboard sharing. Recheck approval, paging, profile masking and import preflight on client changes.

## 2026-11-12 - Release 0.14.0 and RPM packaging

- State: RPM packaging validated with nFPM and Rocky Linux 9.3.
- Evidence: `todo/2026-11-12-release-0.14.0.md` records the release and package checks.

## 2026-10-12 - Development follow-through

- State: done; committed locally
- Scope: restore all 51 remaining dormant Dashboard tests in domain owners;
  controlled Alert pre-write drift checks and partial execution results;
  bounded dashboard API capability diagnostics; opt-in portable native-v2
  exports; stable read-only Playlist inventory.
- Result: all 51 cases remain useful and unique; remove the obsolete routing
  module, not coverage. New feature contracts retain archival defaults,
  opaque specs, ownership guards, namespace validation and approval boundaries.
- Evidence: per-case inventory in `todo/2026-10-12-dashboard-test-reconciliation.md`;
  combined checks and live boundaries in `todo/2026-10-12-development-follow-through.md`.
- Checks: Rust 2,124 passed, one ignored; fmt, Clippy, docs/contracts, generated
  artifacts and architecture passed. Isolated 12.0.10/13.2.1 feature acceptance
  confirms floor errors and current native/Playlist/ownership behavior.

## 2026-10-11 - Deep project review and maintainability convergence

- State: done; committed locally
- Scope: Rust shared auth/HTTP/files, dashboard folder and ownership guards,
  alert/datasource route encoding, access role/import behavior, sync artifacts,
  and profile secret integrity plus Linux backend selection.
- Convergence: Simplify import lookup adapters and duplicate auth resolution;
  remove 16 exact test copies and two obsolete prototype self-tests, preserving
  the real Alert assessment assertion; restore three unique dormant interactive
  cases to active coverage. Development priorities are recorded in
  `todo/2026-10-11-development-convergence.md`.
- Current Update: Reproduced guarded import mismatches, lost team-admin roles,
  new-org preview failure, prune deserialization failure, credential corruption
  and authentication precedence defects; regression repairs are integrated.
- Review Result: Full Rust tests (2,052 passed, one ignored), Python (1,213 tests,
  two skipped), fmt/Clippy, documentation contracts, and the five-lane Grafana
  matrix passed. Linux Secret Service cross-target compilation passed.
- Convergence Result: Full Rust gate after removals passed 2,034 tests (one
  ignored); three restored cases each passed exact execution and registration.
  Final fmt/Clippy, AI workflow and architecture checks passed.
  The remaining 51 dormant Dashboard cases need individual reconciliation.
- Boundary: Evidence and known Grafana 13 org-delete skips are recorded in
  `todo/2026-10-11-deep-project-review.md`; real OS-keyring sessions, interactive
  TUI review, and production acceptance remain outside this validation.

- Older entries moved to [`ai-status-archive-2026-09-05.md`](archive/ai-status-archive-2026-09-05.md).
- Older entries moved to [`ai-status-archive-2026-09-10.md`](archive/ai-status-archive-2026-09-10.md).

## 2026-09-10 - Grafana 13.2.1 compatibility verification
- State: done
- Scope: Refresh the maintained 13.x image to 13.2.1 while retaining 12.0.10 and 12.4.9 regression lanes.
- Current Update: Both live clients reproduced the org-delete HTTP 500; only 13.2.0 and 13.2.1 qualify for the exact-response fixture exception. Added dashboard JSON-preservation and permission-error regression coverage.
- Result: Full Rust/Python quality, generated-doc checks, the five-lane live matrix, and independent diff review passed.
- Boundary: Native-v2 preservation tests exercise client payloads, not server validation of unknown fields. Prompt exports still require Grafana UI datasource selection; beta and optional feature expansion remain out of scope.

## 2026-09-05 - Grafana 12 compatibility and screenshot retirement
- State: done
- Scope: retire dashboard screenshot/browser artifacts, use UID-only datasource writes, and pin released Grafana 12.0/12.x/13.x live lanes.
- Current Update: Screenshot commands and dependencies are removed from both maintained CLIs; datasource mutation flows use UID routes without numeric write fallback; the live matrix records health versions for 12.0.10, 12.4.9, and 13.2.0.
- Review Update: Smoke uses Cargo's reported executable, cleans owned containers by recorded ID even after startup failure, and validates HTTP status plus JSON before allowing the pinned 13.2.0 org-delete exception. Independent org export/diff/update coverage remains enabled.
- Boundary: Grafana 13.2.0 has an upstream organization-delete regression, so only the dependent missing-org/replay fixtures are skipped after the exact server response is observed; ordinary datasource and dashboard workflows remain covered.

- Older trace history moved to [`archive/ai-status-archive-2026-03-24.md`](docs/internal/archive/ai-status-archive-2026-03-24.md).
- Detailed 2026-03-27 entries moved to [`archive/ai-status-archive-2026-03-27.md`](docs/internal/archive/ai-status-archive-2026-03-27.md).
- Detailed 2026-03-28 task notes were condensed into [`archive/ai-status-archive-2026-03-28.md`](docs/internal/archive/ai-status-archive-2026-03-28.md).
- Detailed 2026-03-29 through 2026-03-31 entries moved to [`archive/ai-status-archive-2026-03-31.md`](docs/internal/archive/ai-status-archive-2026-03-31.md).
- Detailed 2026-04-01 through 2026-04-12 entries moved to [`archive/ai-status-archive-2026-04-12.md`](docs/internal/archive/ai-status-archive-2026-04-12.md).
- Keep this file short and current. Additive historical detail belongs in `docs/internal/archive/`.
- Older entries moved to [`ai-status-archive-2026-04-13.md`](docs/internal/archive/ai-status-archive-2026-04-13.md).
- Older entries moved to [`ai-status-archive-2026-04-14.md`](docs/internal/archive/ai-status-archive-2026-04-14.md).
- Older entries moved to [`ai-status-archive-2026-04-15.md`](docs/internal/archive/ai-status-archive-2026-04-15.md).
- Older entries moved to [`ai-status-archive-2026-04-16.md`](docs/internal/archive/ai-status-archive-2026-04-16.md).
- Older entries moved to [`ai-status-archive-2026-04-17.md`](docs/internal/archive/ai-status-archive-2026-04-17.md).
- Older entries moved to [`ai-status-archive-2026-04-18.md`](docs/internal/archive/ai-status-archive-2026-04-18.md).
- Older entries moved to [`ai-status-archive-2026-04-19.md`](docs/internal/archive/ai-status-archive-2026-04-19.md).
- Older entries moved to [`ai-status-archive-2026-04-20.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-04-20.md).
- Older entries moved to [`ai-status-archive-2026-04-26.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-04-26.md).
- Older entries moved to [`ai-status-archive-2026-04-27.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-04-27.md).
- Older entries moved to [`ai-status-archive-2026-04-28.md`](/Users/kendlee/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-04-28.md).
- Older entries moved to [`ai-status-archive-2026-05-02.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-05-02.md).
- Older entries moved to [`ai-status-archive-2026-05-14.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-05-14.md).
- Older entries moved to [`ai-status-archive-2026-05-16.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-05-16.md).
- Older entries moved to [`ai-status-archive-2026-05-25.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-05-25.md).
- Older entries moved to [`ai-status-archive-2026-05-28.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-05-28.md).
- Older entries moved to [`ai-status-archive-2026-06-11.md`](/Users/ken/work/grafana-utils/docs/internal/archive/ai-status-archive-2026-06-11.md).
- Older entries moved to [`ai-status-archive-2026-07-12.md`](/Users/ken/work/grafana-utils/.worktrees/grafana13-all-improvements/docs/internal/archive/ai-status-archive-2026-07-12.md).
- Older entries moved to [`ai-status-archive-2026-07-17.md`](archive/ai-status-archive-2026-07-17.md).
