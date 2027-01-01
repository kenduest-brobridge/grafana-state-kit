# Rust architecture maintenance

## A71–A74 preflight and datasource imports

Baseline dev 4e8292e7. Preserve preview defaults, overwrite, receipts, recovery and live target rechecks. No new CLI options or framework.

- [x] A71 Reject negative preflight counts and overflow before apply intent. Offline CLI reproduced negative blockingCount and cancellation of package blockers.
- [x] A72 Share strict summary readers across validation and rendering. Preserve explicitly optional fields.
- [x] A73 Report datasource execution failure once per failed row while keeping acknowledgement and journal order.
- [x] A74 Reuse routed datasource source records and review across output modes without caching live state across writes.

### Verification

- 529 focused Rust tests passed. Build, rustfmt, Clippy all targets with warnings denied and diff checks passed. Eleven local CLI cases covered valid intent, missing or invalid counts, cancellation, overflow and alert blockers. No live workspace apply.
- Isolated Grafana 12.0.0, 12.0.10, 12.4.18 and 13.4.1 passed workspace package-test and live preview, duplicate source rejection, matching JSON/table/text fingerprints, guarded overwrite and stale fingerprint refusal. A rejected second POST returned HTTP 400 with one progress report. The first UID existed and the third was absent.
- 12.0.10, 12.4.18 and 13.4.1 also passed the datasource smoke matrix including org recreation. Skipped the org deletion scenario on 12.0.0.
- Claude diff review and local review found no outstanding regression. Discovery already rejects duplicate org IDs. Optional counts may be absent, but explicit null is invalid.

## A66–A70 import review

Baseline dev 7b18548a. Preserve CLI, preview defaults, overwrite and recovery guards. Check focused tests, isolated Grafana 12/13 CLI workflows and integrated diff.

- [x] A66 Share missing-org datasource preflight across preview and apply. Preview still permits omitted secrets.
- [x] A67 Validate created organization IDs and record confirmation consistently.
- [x] A68 Compare datasource export identity with the same verified target used for review.
- [x] A69 Require the shared preflight summary for dashboard dependencies.
- [x] A70 Isolate Alert and Datasource preview rendering within their domains.

### Verification

- Review follow-up on isolated Grafana 13.4.1 verified per-datasource JSON rows for new organizations and rejection of malformed secret placeholders without a value map. Valid placeholders can still be previewed without secrets. Keep rejecting invalid or conflicting organization IDs before confirming creation.
- 411 focused Rust tests passed. Rechecked both new unit tests after review. Build, rustfmt, Clippy all targets with warnings denied, shell syntax, quality-ai-workflow and diff checks passed.
- Isolated CLI runs on Grafana 12.0.10, 12.4.18 and 13.4.1 passed Dashboard restore and multi-org import, Datasource matching and mismatching orgs, missing-org preview and recreation, Alert restore and replay. The recovery rejection used an export marked with a synthetic beforeUpdate value.
- Grafana 12.0.0 passed Dashboard and Alert restore, Datasource matching and routed table/JSON preview plus creation using an edited source org ID. This avoided deleting an org on that version. No server-to-server migration matrix or full suite in this round.

## A61–A65 write safety and routed imports

Baseline dev daf6d0fb. Keep the CLI and existing safeguards. No new options or general import framework.

- [x] A61 Reject write redirects without following them. Keep read behavior.
- [x] A62 Validate datasource creation evidence for add and import before reporting success.
- [x] A63 Explain journal failures before sending and after confirmation with accurate partial progress.
- [x] A64 Record the actual organization for Alert create-only receipts.
- [x] A65 Share routed datasource planning and numeric totals across output formats. Preserve fresh write checks.

### Verification and review

- Real CLI on isolated Grafana 12.0.0, 12.4.18 and 13.4.1 verified assigned and explicit UIDs, two-org table and JSON previews, fingerprinted overwrite, blocked journal path before POST, datasource recreation, missing-only Alert preview, creation and repeat. The post-confirmation disk failure progress check was a unit test.
- Loopback CLI rejected 302, 303, 307, 308, unrelated JSON and conflicting UID with one POST each. A matching response succeeded. A separate Alert fixture verified a retained org 7 journal after partial failure.
- Fixed a macOS nonblocking test socket after a Workspace fixture failed. Full Rust rerun passed 2,506 with one ignored. Clippy all targets with warnings denied, rustfmt and quality-ai-workflow passed.
- Claude scored sanitized excerpts 8.5 for architecture, 8 for low coupling, 8 for maintainability and 8.3 overall. Shared UID validation and reported server-assigned UIDs. Retained fresh organization checks instead of trusting a stale snapshot.
- Verified a 12.0.0 export against 12.4.18 where source 2 received target 3 before source 3. The CLI stopped before datasource writes and kept the confirmed organization receipt. An empty organization can remain. Check IDs before any retry because routing matches by ID. No automatic remapping or removal.
- Pre-commit review added 301 coverage and reproduced false confirmation when Grafana assigns a UID but returns no matching name. Require name evidence in that case. The three live versions rejected the proposed dotted UID fixture with HTTP 400, so the UID policy stays unchanged.

## A56–A60 focused maintenance

Baseline dev 610a9575. Preserve preview, explicit writes, recovery and the current CLI. No new features or general framework.

- [x] A56 Distinguish missing or invalid package-test counts from zero. Preserve nested provider evidence and known blockers.
- [x] A57 Separate Alert import planning from preview and writes without changing guard order.
- [x] A58 Group Status modules under their owner and keep the existing public paths.
- [x] A59 Hide datasource status internals. Route staged and live reads through the datasource exports.
- [x] A60 Share GET /api/org for Access, Dashboard and Datasource. Keep distinct search response contracts.

### Verification and review

- Reproduced false ready status in staged and live readers before the fix. Claude identified differences for nested secret and alert blockers and the aggregate count. Both readers now use the strongest evidence per category and only use the aggregate as a fallback. Local and live Alert payloads already validate receiver and name before indexing.
- Used the debug grafana-util binary and isolated containers from scripts/test-rust-live-grafana.sh on 12.0.0, 12.4.18 and 13.4.1. Each passed dashboard and Alert export, workspace package-test and live preview, status live with datasource inventory, Alert restore, diff, fingerprint-guarded overwrite, backup and recreation. These were per-version runs.
- The generated bundle reported blocked on each server. Controlled package-test inputs with live reads gave ready for valid counts, partial for missing and mistyped counts, and blocked for known, nested secret, nested alert and aggregate blockers. Current-org 401, 403, 500, empty and malformed responses use local HTTP fixtures.
- Rust quality passed 2,501 tests with one ignored. Without TUI the Status CLI and Overview targets passed 14 and 29 tests. Architecture checks had nine size warnings and no hard failures.
- Sanitized excerpt review scored AGY 7.5 and Claude 7.5 overall. The empty UID collision suggested by AGY is already prevented by read_live returning None before lookup. Claude identified an optional blocker supplied as a string. Reproduced false ready on 13.4.1, then rejected invalid counts as partial while retaining absent optional fields. Reran 268 Sync tests, fmt, Clippy and all three live runs after this last change. Scores predate that change.
- [x] Reproduced a false ready result when a nonempty summary accompanied an empty package. Both paths now prefer package counts and use the same plan-only warning source. Passed 269 Sync tests, fmt, Clippy and status live with conflicting inputs on isolated Grafana 12.0.0, 12.4.18 and 13.4.1. Track grouped dev commits and CI in GitHub Actions.

## Integration review through A55

- [x] Reviewed the combined changes for write safety, error handling and contract drift. A native export followed a linked resource-v1 directory and created an external index. Check directories below the selected output root during planning and again before publication. This does not guarantee protection against concurrent filesystem swaps.
- [x] The debug CLI with a local HTTP fixture refused linked destinations for both preview and overwrite. Normal preview wrote nothing and normal overwrite produced the index. Rust quality passed with 2,494 tests passed and one ignored. Docs surface, workflow, manpage, HTML and whitespace checks passed. Verify the grouped dev push via GitHub Actions.

## Team recovery and shared boundaries

- [x] A51 Make interrupted Team writes recoverable using existing evidence and explicit failure context.
- [x] A52 Show retained admin demotions during Team preview.
- [x] A53 Reduce redundant Team inventory work without caching write-time identity checks.
- [x] A54 Narrow Status dependencies on Sync implementation details.
- [x] A55 Reduce direct HTTP coupling in an existing large module.

### A51–A55 decisions and evidence

- Claude's planning review highlighted uncertain write outcomes. Preserve HTTP status and report the failed step and acknowledged member changes. Verify live state against the journal or original backup before manual recovery. No automatic rollback, new flags or prompts.
- Planning already fetched one inventory. Indexed names and ID aliases for multi-row lookup only. Each write still checks fresh data. Status uses the Sync facade. Dashboard authoring takes callbacks from live adapters.
- Ran the debug CLI separately on isolated Grafana 12.0.0, 12.4.18 and 13.4.1. Verified text, JSON and table demotion previews with GET only, one team search for two rows, and a local proxy returning 503 after Grafana accepted the role PUT. Verified a single PUT, removal refusal without confirmation, restore with confirmation, admin readback and unchanged backup. Dashboard get, clone, publish preview, overwrite, readback, export and local status overview passed on all three. Watch event handling has unit coverage only.
- After adding an explicit fixture URL and the collision regression, `cargo test --locked --offline --lib -- team_ authoring build_overview_document` passed 128 tests. Debug build, formatting, Clippy, workflow and diff checks passed. Repeated Team tests on all three versions after the correction. Injected duplicate identities stopped before backup and writes.

- All seven architecture tests passed. Static scores for architecture / isolation / maintainability / overall from sanitized excerpts were AGY 7.5 / 7.5 / 6.5 / 7.0 and Claude 8.2 / 7.7 / 7.8 / 8.0. Neither ran the CLI. Scores precede the duplicate-member correction.
- AGY identified normalized member collisions. A 12.0.0 read-only preview accepted an injected duplicate roster before the fix. Reject ambiguous identities at snapshot creation. The snapshot builder supplies all three roster keys. Dashboard get and clone also use no-clobber persistence after fetching.
- Remaining tradeoffs include bidirectional Status and Sync dependencies, repeated live inventory checks and linear team matching in org-user import. Promotions have less preview detail than demotions. No extra prompts or broad module changes.

## Import boundaries and dependency direction

- [x] P1 A46 Separate team import planning, execution and reporting.
- [x] P1 A47 Consolidate membership removal and provisioning checks at planning and execution.
- [x] P1 A48 Require explicit intent at programmatic Access and Alert import entry points.
- [x] P2 A49 Reduce Status coupling to Overview types.
- [x] P2 A50 Limit direct HTTP dependencies and guard the boundary.

### A46–A50 verification and decisions

- Claude reviewed the plan. Preserve CLI defaults, require explicit intent for internal writes and keep restore confirmation independent of implicit replacement. Regression tests reproduced missing checks before I/O. Team planning rejects late blocked rows before backup. Execution rechecks the approved snapshot and roster. Command modules retain HTTP wire types. The syntax guard checks direct imports and paths, without resolving macro expansion.
- `make quality-rust` passed 2,488 tests with one ignored, formatting and Clippy. `make quality-ai-workflow` and `git diff --check` passed.
- Ran the debug CLI separately against isolated Grafana 12.0.0, 12.4.18 and 13.4.1. Verified exact team identity, removal refusal and recovery, dashboard backup refusal, overwrite and confirmed restore, staged overview JSON from the exported dashboards, and confirmed Alert restore with fingerprint and readback. Local HTTP fault injection against each instance verified Access and Alert interruption on concurrent edits and successful Access replay. No direct instance-to-instance transfer.

- First static review gave AGY 7.5 and Claude 7.8 overall. Fixed create-only org and member drift checks, separated blocked counts from planned team updates and added failing row and earlier totals to partial errors. Resource-specific approval rules remain intentional. Multi-request writes are not transactional and a final read cannot rule out a later concurrent write.
- After those fixes, 16 focused tests passed along with debug build, formatting, Clippy and workflow checks. Reran the team CLI scenarios on all three versions, including blocked JSON and text totals, create-only preview, creation and membership readback.

- Final static scores on sanitized excerpts (architecture / isolation / maintainability / overall) were AGY 8 / 7.5 / 7.5 / 7.7 and Claude 8.3 / 7.5 / 8 / 8.1. Neither reviewer ran the CLI. Remaining considerations include repeated inventory reads for identity checks, Status and Sync dependencies, and preview visibility of retained members losing admin status. Membership removal confirmation does not cover a role change. No change to approval semantics.

## Write boundaries and identity

- [x] P1 A41 Share write intent checks across Dashboard, Alert and Access without changing command semantics.
- [x] P1 A42 Keep profile resolution outside Grafana HTTP transport.
- [x] P1 A43 Separate planning, execution and reporting in a large import workflow.
- [x] P2 A44 Minimize empty directories after failed exports without deleting shared paths.
- [x] P2 A45 Align team name comparison and reject ambiguous or changed identities.

### A41–A45 verification

- Ran the debug grafana-util binary against isolated Grafana 12.0.0, 12.4.18 and 13.4.1. All passed profile authentication, exact and inexact team/user imports, removal refusal and confirmed team membership recovery. Dashboard export preview, read-only index refusal, overwrite, import preview, direct overwrite, restore preview and confirmed restore passed on each version.
- Local fault injection in front of real Grafana confirmed that Access rejected an invalid later row without writing, stopped at a concurrent second-row edit with one completed write, and replayed successfully. Alert contact-point updates stopped at drift. Backup refusal and mixed previews passed. These were independent runs per version, without a direct server-to-server transfer.
- The initial Rust pass caught a default provisioning YAML path regression after directory creation was deferred. Corrected the path and reran the failing test. Nine focused tests passed, including nested rollback, foreign directory preservation and planning read counts. Rust tests passed 2,483 with one ignored.

### A41–A45 decisions and review

- Final static reassessment after fixes and CLI checks (architecture / isolation / maintainability / overall) gave 8 / 7.5 / 7.5 / 7.7 from AGY and 8.2 / 7.3 / 7.5 / 7.7 from Claude. Both prioritized separating team import planning from writes and consolidating removal guards. Claude also flagged Status dependencies on Overview types. AGY highlighted direct HTTP imports. Reviewers received sanitized excerpts and reported test results. They did not run the lab. Final make quality-rust, make quality-ai-workflow and git diff --check passed.

- Dashboard and Alert use the same preview decision. Access shares parser defaults across its four resources and checks them against the same truth table. Preserve resource-specific approval, fingerprint and organization guards. The Alert action policy is distinct from execution mode.
- Resolve profiles and credentials in the command layer. The dependency test rejected the old profile import. Split Access user batch preparation, execution and reporting. Reject case-only team mismatches and duplicate names before writing. Regular bundles resolve by exact name across instances. Recovery also checks the saved target identity.
- Stage missing export trees under a private temporary directory on the destination filesystem. Publication tracks created directories on Unix and attempts nonrecursive cleanup in reverse order only for matching device and inode. Preserve foreign files and replacements. Process termination and concurrent filesystem changes can still leave directories. Resolve the default provisioning path from its existing ancestor before publishing.
- Claude reviewed the plan. Independent static reviews of the same sanitized excerpts scored architecture / isolation / maintainability / overall at 7 / 6 / 6 / 6 (AGY) and 7.5 / 6.5 / 7 / 7 (Claude). Scores precede follow-up fixes for repeated inventory reads during planning, directory rollback and Alert policy naming. Live identity checks still run before writes.
- Further review candidates include team import phase separation, explicit execution intent for internal callers, duplicated removal checks, direct HTTP dependencies and macro arguments outside the AST checker. No CLI bypass was reproduced. StagedInputs already lives in a protected contract. User plans without overwrite skip execution before the org check.

## Batch planning and shared inputs

- [x] P1 A36 Plan all access user records before executing any mutation.
- [x] P1 A37 Reduce repeated user inventory reads without weakening live target checks.
- [x] P2 A38 Share dashboard destination checks between preview and publication.
- [x] P2 A39 Pass staged input data independently of CLI types through workspace, status and overview.
- [x] P2 A40 Check relative module references in architecture tests.

### A36–A40 verification

- Isolated Grafana 12.0.0, 12.4.18 and 13.4.1 passed CLI dashboard preview, conflict refusal, read-only index preservation and overwrite. Access rejected a malformed batch without writing. A concurrent edit on row two stopped execution after one update, preserved the edit and left row three untouched. Replay succeeded with one full inventory and three filtered reads for three stable identities. Creates and identity changes retain full checks. Earlier successful writes are not rolled back.
- The full Rust live smoke script passed on 12.4.18 and 13.4.1. The floor received focused tests only. No direct server-to-server transfer was tested. Eight local CLI cases exercised explicit staged sources with malformed unselected inputs.
- Rust quality passed 2,474 tests with one ignored, formatting and Clippy. Dependency checks cover relative paths and root globs in protected modules. Unresolved protected files fail the test. Macro expansion and indirect aliases are outside its scope.

### A36–A40 review

- Independent reviews of sanitized structure and selected excerpts scored architecture / isolation / maintainability / overall at 7 / 5.5 / 6 / 6.2 (AGY) and 7.5 / 6 / 6.5 / 7 (Claude). After scoring, moved StagedInputs into a dependency-free contract module, rejected root glob imports and reported the failing Access row with prior completion counts. Repeated Access live checks and staged CLI cases after these changes.
- A failed export can leave empty directories. Avoid deleting potentially shared paths during rollback. Team lookup still requires exact names and stable IDs. Case-only name differences can cause refusal and need separate identity-policy review. No bypass of protected file checks was found because unresolved files trigger an assertion.

## Export safety and dependency follow-up

- [x] P1 A30 Check destination conflicts in dashboard export previews without writing.
- [x] P1 A31 Prevent interrupted dashboard exports from leaving misleading indexes.
- [x] P1 A32 Share alert contact reads during live planning only. Recheck before writes.
- [x] P2 A33 Separate artifact path logic from profile configuration lookup.
- [x] P2 A34 Group private status and datasource modules under their owners.
- [x] P2 A35 Share source selection rules across workspace commands.

### Acceptance and limits

- Dashboard preview checks output paths, history, stale native objects and organization directories. A failed second dashboard fetch leaves the original files untouched. An injected late index conflict rolls back an earlier creation, overwrite and history removal without overwriting the concurrent change. Confirmations print after publication. A process kill or power loss during publication can still leave mixed files.
- Alert contact reads on three real versions were one per preview and one planning read plus two checks in the race test. Only the first PUT ran. The second contact retained the concurrent edit and the third stayed unchanged.
- Profile configuration lookup moved outside common path resolution. Six private roots moved under status, shared status contracts or datasource. Dependency tests cover profile lookup and shared status imports.
- Reproduced a scan reading an invalid unselected bundle. The CLI now returns overview, project status and plan for scan, test and preview with explicit input and malformed discovered alternatives.
- Full isolated CLI scope passed Grafana 12.4.18 and 13.4.1. Separate Grafana 12.0.0, 12.4.18 and 13.4.1 containers passed overwrite, dry-run, read-only index refusal with byte-for-byte backup preservation and alert race checks. No direct server-to-server transfer was tested.
- Rust quality passed 2,471 tests with one ignored. Docs surface, generated manuals and HTML, workflow and whitespace checks passed. The post-review fallback for filesystems without hard links passed 43 focused export tests and Clippy. Unsupported links were simulated.

### Review of A30–A35

- AGY scored architecture / isolation / maintainability / overall 7.5 / 6.5 / 6.5 / 7. Claude scored 7.5 / 6.5 / 7 / 7. Both saw the same sanitized structural inventory and selected Rust excerpts. Scores precede the hard-link fallback.
- Both raised hard-link support. When linking is unsupported or denied, preserve the original via a synced copy with identity checks. Repeated CLI overwrite, read-only refusal and verbose confirmation tests on 12.0.0, 12.4.18 and 13.4.1 after this change.
- Both flagged per-record Access planning. The existing batch snapshot checks external management, credentials and removals before the first write. No bypass was demonstrated. Consider materializing all plans first if those checks diverge. Investigate repeated inventory reads separately without weakening drift checks.
- Remaining tradeoffs include shared overview arguments between workspace and status, direct-path-only architecture tests and possible empty directories after failed exports. These are outside the six scoped changes.

## Whole-crate review follow-up

- [x] P0 A18 Respect explicit workspace preview inputs before discovery.
- [x] P1 A19 Preflight mixed export path conflicts before writing.
- [x] P1 A20 Separate dashboard export phases and share native writes and indexes.
- [x] P1 A21 Reuse contact point inventory within alert preview.
- [x] P1 A22 Explain recovery after partial access user creation.
- [x] P1 A23 Separate user import planning, preview and execution.
- [x] P1 A24 Resolve dashboard import mode independently of call order.
- [x] P2 A25 Import shared connection and output types from their owners.
- [x] P2 A26 Reduce reciprocal status and workspace dependencies.
- [x] P2 A27 Share profile and artifact workspace resolution.
- [x] P2 A28 Move private crate roots under their owning modules.
- [x] P2 A29 Guard dependency boundaries in architecture tests.

### Acceptance

- The actual CLI previously accepted a missing explicit desired file next to a discovered bundle and target. It now exits 1. With a valid explicit file it returns a sync plan. Conflicting explicit sources fail, while dashboard and alert exports can still be combined.
- The mixed native path collision regression failed before the fix. Ambiguous filenames are resolved before writing and the fetched documents reused. Other I/O or network failures can still interrupt an export.
- Dashboard import derives mode from explicit intent even before normalization. Nine older apply tests required explicit write intent. Direct overwrite, preview and organization creation checks remain distinct.
- Access validates the batch before mutation and rechecks each live target. Mocked post-create role and admin errors preserve the HTTP status and identify the account and unconfirmed step. Alert preview reuses the contact inventory without caching write checks.
- Six private modules moved under CLI and dashboard. Workspace no longer dispatches status commands. Shared status models and rendering do not depend on workspace. Status still consumes workspace domain builders. Profile config errors propagate during artifact resolution.
- Rust quality passed with 2,463 tests passing and one ignored, including five architecture checks. Moving four TUI checks into the library removed duplicate test compilation. Formatting, Clippy with warnings denied, quality-ai-workflow and diff checks passed.
- Isolated CLI smoke passed full scope on Grafana 12.4.18 and 13.4.1, restore and diff scope on 12.0.0. These are separate per-version runs. No direct migration between servers was tested.

### Independent review

Both reviewers received the same sanitized Rust structure and selected excerpts. AGY scored architecture, isolation, maintainability and overall 6.5 / 5.5 / 6 / 6. Claude scored 7.5 / 6.5 / 7 / 7. Each overall score increased by 0.5 relative to the earlier whole-crate sample. These are subjective assessments.

- Consider separating profile lookup from artifact path construction and grouping remaining private status and datasource modules. Keep shared TUI styling consistent.
- Export dry runs omit some destination checks. Interrupted writes can still leave indexes behind the files. Review destination checks and recovery together before changing export semantics.
- Live alert planning still reads contact lists repeatedly. Any optimization must preserve fresh per-write checks. Preview caching is intentionally scoped to a single invocation.
- Verified V2 passes a validated context and obtains LiveImport before execution. Access recovery checks the batch for credentials, externally managed fields and membership removals before the per-user loop. The excerpt reviews did not establish a bypass.

## Pre-push review

- [x] Reproduced and fixed an omitted URL overriding the profile or environment in `dashboard convert raw-to-prompt`. Confirmed the actual CLI selected the expected HTTP fixture for all three URL sources. Corrected the command path in conversion errors.
- [x] Reject blank and dot-only path segments (`.` and `..`) before sending alert item requests. Regression checks cover reads and deletes.
- [x] Rust quality passed with 2,500 tests passing and one ignored. Rechecked 29 conversion tests after correcting the diagnostic text. Track the push checks on the final dev commit in GitHub Actions.

## Follow-up plan

- [x] P1 A13 Separate raw CLI intent from validated dashboard execution mode and policy.
- [x] P1 A14 Carry resolved dashboard arguments, replay input and single-file source in one context.
- [x] P1 A15 Identify alert resources explicitly instead of inferring them from URLs.
- [x] P2 A16 Move dashboard import terminal output to rendering boundaries.
- [x] P2 A17 Clamp detail scrolling to wrapped terminal rows and the visible viewport.

Keep preview, overwrite, recovery and API behavior unchanged. Check targeted regressions, lint, CLI workflows on isolated Grafana 12 and 13 and request sanitized independent review.

### Follow-up results

- Both CLI runners normalize intent. Both writers require LiveImport. Internal replay and authoring still set execution explicitly. Classic summaries and recovery use the original single-file path.
- Alert reads use explicit identities. A failing regression demonstrated whitespace-only names reached the request callback. They now fail locally. Policy inventory 404 yields no prune candidates, with no write authorization.
- Wrapped row counts cover status, impact, topology, governance, audit and native V2 review. Verified with terminal buffers and test backends. Recheck Ratatui rendered line info when upgrading.
- Isolated real CLI smoke passed restore/diff on 12.0.0 and full scope on 12.0.10, 12.4.18 and 13.4.1. The runs overlapped review fixes. No complete server-to-server migration matrix or rerun of every image after the last edits.
- Rust suite passed 2,497 with one ignored. After review, 159 focused dashboard import and alert tests passed. Default Clippy, formatting, diff and AI workflow checks passed. The no-default-features build has dead-code warnings.
- Sanitized static reviews improved from AGY 7.5 and Claude 8 to AGY 8 and Claude 8.5. Keep preview indexes target-local. Borderless V2 and bordered panes share wrap measurement but retain separate scroll state.

## Initial plan

Baseline dev b3060614. Keep the CLI small, preview by default, direct --overwrite, guarded writes and recovery. No new features or deployment.

- [x] A01 Share connection resolution and verify explicit URL precedence.
- [x] A02 Move datasource connection dependencies out of dashboard.
- [x] A03 Use one dashboard import workflow for request and client callers.
- [x] A04 Normalize execution mode and import policy for dashboard safety decisions.
- [x] A05 Share auto and explicit dashboard format restrictions.
- [x] A06 Centralize alert routes and API negotiation.
- [x] A07 Remove command dependencies from the Grafana transport boundary.
- [x] A08 Separate native V2 planning, validation, rendering and execution.
- [x] A09 Use typed V2 actions through planning and execution.
- [x] A10 Share TUI paging behavior based on visible rows.
- [x] A11 Extract large embedded tests to sibling modules.
- [x] A12 Document and test dependency boundaries.

Acceptance: focused regression checks, Rust tests and lint, real CLI against isolated Grafana 12.0, latest locally available 12 and 13, independent AGY and Claude review of sanitized changes. Record exceptions and remaining scope.

## Integration notes

- Connection resolution now respects explicit URL, environment, then profile. The real CLI rejected a missing URL for both dashboard list and status resource list. An invalid environment URL no longer overrides explicit localhost. These checks stopped before authentication.
- Classic and V2 keep distinct capabilities. Specific Classic-only arguments take precedence over prerequisite flags when reporting errors. Both CLI runners normalize execution. Internal replay and authoring preserve their own mode.
- Alert collection and item routes share encoding. Request tests now expect Off%20Hours, matching the live client. Native preview APIs remain opt-in and legacy write contracts are unchanged.
- Shared terminal paging passed 17 focused checks. Local CLI in tmux at 60×18 and 120×18 moved detail focus and returned to the initial view. Wrapped paragraphs still have logical line end bounds.
- Initial independent sanitized excerpt reviews scored maintainability 7.5/10 each. Replaced substring architecture checks with test-only Rust syntax traversal. V2 separates intent failure before sending, unconfirmed remote response, and receipt failure after confirmed creation. Missing-only and reviewed writes are mutually exclusive. Multi-org warning reuse applies only to Classic.
- Isolated `scripts/test-rust-live-grafana.sh` passed full Grafana 12.4.18, 13.4.1 and 12.0.10 plus restore scope 12.0.0. The full 12.0.0 run stopped on HTTP 500 from the fixture's DELETE /api/orgs/2. The later V2 journal diagnostic change was included in the 13.4.1 and 12.0.10 reruns. No cross-server migration matrix was run.
- Final `cargo test --locked --offline --quiet --no-fail-fast -- --test-threads=4` passed 2,491 with one ignored. Clippy all targets with warnings denied, rustfmt, git diff checks and quality-ai-workflow passed. An earlier alert fixture returned empty stdout after five seconds. The final suite passed without changing the fixture.
- Second sanitized review scored AGY 7.5 and Claude 8 out of 10. Tightened API direct dependency checks to an allowlist afterward, then reran architecture tests and Clippy. Relative paths and macro expansion remain outside the syntax check. Future work can reduce resolved argument copies and distinguish CLI input from internal execution state.
