# ai-changes-archive-2026-12-26

## 2026-06-11 - Datasource browse support review split
- Summary: Moved datasource browse review-evidence projection and safe changed-field filtering into a dedicated support review module while keeping support.rs focused on browse documents, item rows, and detail facts.
- Tests: cargo test --quiet datasource_browse --features tui; make quality-rust; make quality-architecture; cargo check --quiet --no-default-features --all-targets; python3 scripts/tui_inventory_report.py --json; make quality-ai-workflow
- Impact: `datasource/browse/support.rs` is now below the architecture warning threshold, reducing the warning list from three files to two without changing public CLI paths, help text, generated docs, or interactive behavior.
- Rollback/Risk: Low; this is a structural move of existing review projection code covered by focused datasource browse detail/review tests and downstream datasource inspect/snapshot re-export checks.
- Follow-up: Continue reducing the remaining shared warning-threshold files: review_contract and shared browser session.
