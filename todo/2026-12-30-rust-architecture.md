# Rust architecture maintenance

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
