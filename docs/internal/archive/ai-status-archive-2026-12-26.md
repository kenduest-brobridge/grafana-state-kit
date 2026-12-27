# ai-status-archive-2026-12-26

## 2026-07-17 - Dashboard schema v2 resource import
- State: Done
- Scope: explicit resource-v2 dashboard import lane, single-namespace `/apis` mutation contract, operator docs, and command-surface contract
- Current Update: Review/fix wired the production client entrypoint to the native lane, added strict collection and item/write response validation, lane-specific output columns, structured dry-run JSON, contained source discovery, terminal cancel semantics, secret-safe rendering and partial failures, guarded unknown ownership, stripped server-owned labels, and enforced dry-run-only output selectors.
- Result: The public CLI now reaches only the namespaced v2 API for resource input, rejects malformed or escaped inputs before mutation, and reports an unchanged live replay as `no_change` on Grafana 13.1.
