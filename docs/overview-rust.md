# Grafana Utils Rust Architecture for Maintainers

這份文件是 `rust/` crate 的工程維護導覽。目標是：新加入人員不需要先看每一行程式，就能理解資料流、模組邊界與最小修改路徑。

## 1) 這個 crate 在做什麼

從 `rust/src/lib.rs` 的 `#[path]` 對照 Rust 模組名稱與實體檔案。以下路徑以 `rust/src/` 為基準。

| 公開入口 | 程式碼 | 責任 |
| --- | --- | --- |
| `dashboard`、`datasource`、`alert`、`access` | `commands/` 下的同名目錄 | 資源讀寫、檔案格式、差異與預覽 |
| `export` | `cli/dispatch.rs` | 將備份捷徑交給對應的資源執行器 |
| `status` | `commands/status/`、`commands/snapshot/`、`commands/resource/` | 即時或本機狀態、快照、資源盤點 |
| `workspace` | `commands/sync/`、`commands/resource/import.rs` | 批次預覽、計畫套用、單一資源匯入 |
| `config profile` | `commands/config/profile/` | 設定檔、連線選擇與憑證儲存 |
| `version`、`completion` | `cli/mod.rs`、`cli/completion.rs` | 版本和 Shell 補全 |

`common/` 提供錯誤、輸出、檔案和驗證工具。`grafana/http.rs` 負責 HTTP 傳輸，`grafana/api/` 負責 Grafana API。跨資源的批次流程不影響直接匯出與匯入。

### 修改共用行為時的入口

- CLI 說明、補全和分派由 `cli/mod.rs` 組合。Dashboard 的相依性分析和查詢特徵由 `commands/dashboard/mod.rs` 管理。
- `commands/config/profile/artifacts.rs` 讀取設定並傳入根目錄，`common/artifact_workspace.rs` 只解析執行編號與路徑。各命令決定省略編號時的預設值與更新最新指標的時機。
- `commands/status/mod.rs` 組合 Status 的資料契約、即時與離線彙整、Overview 和終端介面。`project_status::freshness` 提供共用時間判斷。Status 透過 `datasource` 匯出的函式讀取資料來源狀態。Workspace 在 `commands/sync/input_normalization.rs` 共用來源選擇規則。
- `commands/dashboard/export_batch.rs` 讓預覽和正式匯出共用目的地檢查。預覽只檢查路徑，正式匯出才建立目錄、暫存檔及回復資料。多組織的最外層索引與各組織資料一起發布。回復機制只處理程式能捕捉的錯誤。
- `StagedInputs` 在 `commands/status/staged_inputs.rs` 定義，由 `project_status` 共用。Workspace、Status 和 Overview 各自在命令入口轉換輸入路徑，輸出格式不參與來源選擇。
- Workspace 預覽先採用明確指定的來源。指定的檔案讀取失敗時，直接回報錯誤。Workspace 和 Status 共享狀態資料與文字輸出，Status 的資源彙整仍使用 Workspace 的預檢結果。
- Dashboard 混合匯出先檢查檔名碰撞，僅在需要辨識同名檔案的資料夾時預讀原生資源。`export_scope/native.rs` 共用原生文件、寫檔和索引邏輯。
- Access 使用者匯入先對整批執行 `plan_user`，確認可執行後才建立備份及逐筆寫入。`recheck_user` 會查詢最新資料並精確比對身分與權限。建立帳號、全域身分異動及純數字的組織查詢仍讀取完整清單。若執行中目標發生變動，後續寫入會停止，已完成的變更仍保留。

- `commands/connection.rs` 整合各命令的 Profile、認證與組織標頭。`grafana/api` 只接收解析後的連線資料。明確的 URL 優先於環境變數，其次是 Profile。三者都沒有時拒絕連線。
- Dashboard 和 Alert 匯入共用 `common/import_mode.rs`。Access 四種資源共用解析器預設值，測試對照同一套預覽規則。各資源分別檢查指紋、組織建立與成員移除權限。
- Dashboard 匯入從 `commands/dashboard/import_policy.rs` 判斷寫入範圍。`import/apply.rs` 的 `run_import` 共用輸入驗證、備份目的地檢查與格式選擇，後端處理讀取及互動選取。Classic 限制由自動選擇和明確指定格式共用。
- Access 使用者匯入先規劃整批，再準備備份、逐筆執行並彙整結果。團隊名稱用 ASCII 大小寫比對偵測衝突，寫入要求名稱完全相同。一般跨站搬移以名稱尋找目標，回復原站備份還會比對身分識別碼。
- `ImportContext` 保存選定的格式、執行模式、寫入策略及原始輸入。Classic 與 V2 寫入入口都要求 `LiveImport`，預覽無法轉成這個型別。Classic 的進度與摘要由 `import/apply_live_render.rs` 輸出，單檔操作顯示原始檔名。
- 原生 V2 在 `import/resource_v2.rs` 建立計畫、檢查相依性並產生指紋。`resource_v2_preview.rs` 只呈現計畫，`resource_v2_execute.rs` 負責備份、目標複查、寫入與中斷回報。
- Alert 路徑由 `grafana/api/alerting.rs` 管理。比較與寫入規則位於 `commands/alert/live.rs`，跨資源狀態由 `commands/status/project_status_live.rs` 組合。API client 不依賴命令流程。
- `OptionalAlertRead` 區分規則、範本與通知政策清單。規則或範本明細回傳 404 時要核對清單。規則索引只供預覽使用。聯絡點清單可在一次預覽或寫入規劃內共用，每筆寫入前仍重新查詢。
- TUI 詳細內容由 `common/tui/shell.rs` 使用 Ratatui 的 `Paragraph::line_count` 計算換行後的列數。升級 Ratatui 時須檢查 `unstable-rendered-line-info`，並驗證有邊框與無邊框的視窗。
- 在 `rust/` 執行 `cargo test --test architecture` 檢查直接依賴。測試依照模組宣告與 `#[path]` 解析 `crate`、`self` 和 `super` 路徑，未追蹤間接別名及巨集展開。

`grafana-util status overview` 的資料流見 [Overview 架構](internal/overview-architecture.md)。

如果要規劃「整個專案」的概觀看進度、跨 domain status contract、或 project-home /
domain-drill-down / action-handoff 類 TUI 路徑，先讀
`docs/internal/project-status-architecture.md`。那份文件刻意比 `overview` 更上位，
避免把整個專案的 status 架構錯誤地收斂成單一 command 的內部設計。若需要舊的
execution plans、gap lists、或 progress snapshots，改到 `docs/internal/archive/`
查歷史文件，不要把那些已封存草案當成現行 maintainer 導覽。

## 2) 檔案導覽與責任邊界

### 2.1 入口與命令解析

`bin/grafana-util.rs` 先呼叫 `maybe_render_unified_help_from_os_args`，其餘參數交給 `cli::parse_cli_from` 與 `cli::run_cli`。執行錯誤寫到 stderr 後以 1 結束。解析錯誤由 clap 處理。

`cli/mod.rs` 定義 `UnifiedCommand` 和 `DashboardRootCommand` 等公開命令。`cli/dispatch.rs` 將解析結果轉成領域命令，處理位置參數、匯出捷徑和執行器分派。

### 2.2 說明與實際執行

- `cli/help/flat.rs` 走訪公開的 clap 命令樹產生 `--help-flat`。`grouped_specs.rs` 則整理父命令的簡短說明與選項。
- `cli/help/routing.rs` 分派一般說明、`--help-full` 與 `--help-schema`。`contextual.rs` 使用公開解析器產生用法與參數分組。
- `commands/dashboard/help.rs` 保留 Dashboard 專用範例。即使說明能顯示，仍須用 `CliArgs::try_parse_from` 驗證實際語法，並核對分派到的執行器。回歸測試在 `cli/tests/help_rust_tests.rs` 和 `cli/tests/parser_surface_rust_tests.rs`。

### 2.3 Domain orchestrator 層

- `rust/src/commands/dashboard/mod.rs`
  - 導出 dashboard 的 parser 型別、client helper、runner、以及 `rust/src/commands/dashboard/` 子模組共用型別。
  - `run_dashboard_cli` 是核心 runtime 執行入口：normalize、建 client、分派到 export/import/diff/inspect/list/topology/impact/governance/validate/vars 的子流程。
  - inspect 的 query extraction 與 query analysis helper 主要落在 `inspect_query.rs`，live inspect 的 command 路由與 TUI 分工則分別落在 `inspect_live.rs` 與 `inspect_live_tui.rs`。
  - `run_dashboard_cli_with_client` 提供已有 client 的測試/整合替代路徑。
  - `dashboard export` 的 raw metadata contract 會備份 `permissions.json`，但 `dashboard import` 目前仍忽略權限 bundle，只還原 dashboard/folder 與既有 raw inventory。

- `rust/src/commands/alert/mod.rs`
  - 處理 alert 命令入口、legacy/namespaced normalization、`GrafanaAlertClient` 組裝與 routing。
  - `run_alert_cli` 依 `list` / `import` / `diff` / default-export 決定執行路徑。

- `rust/src/commands/access/mod.rs`
  - 處理 access 命令入口與巢狀 dispatch（user/org/team/service-account）。
  - `run_access_cli_with_request` 可注入 request 函式，這是測試時 decouple transport 的主要入口。
  - `run_access_cli` 主要負責 normalize 與 client 注入。

- `rust/src/commands/sync/mod.rs`
  - 處理公開的 `workspace` 命令入口、staged document builder、review/audit/bundle workflow，並把 JSON、bundle inputs、staged document、以及 live fetch/apply helpers 分別收在 `sync/json.rs`、`sync/bundle_inputs.rs`、`sync/staged_documents.rs`、`sync/cli.rs`、`sync/live.rs`。
  - `run_sync_cli` 主要負責 normalize、document routing 與可選 live wiring 的分派。
  - `sync/apply_contract.rs` 定義 apply-intent，`apply_builder.rs` 負責建構，`live.rs` 與 `sync/transport/` 負責執行。
  - Sync data contract is intentionally narrow:
    1. Input contract: the CLI accepts raw JSON arrays or objects from `--desired-file`, `--live-file`, `--lock-file`, `--availability-file`, `--source-bundle`, and `--target-inventory`; live-backed commands only consult Grafana when `--fetch-live` is set and they reuse `CommonCliArgs` plus optional `--org-id` / `--page-size`.
    2. Normalized internal model: `normalize_resource_spec` collapses staged resources into `SyncResourceSpec { kind, identity, title, body, managed_fields, source_path }`; `kind` is lower-cased, `identity` is derived from `uid/name/title/path`, and alert-like resources must keep `managedFields` so ownership stays explicit.
    3. Output contract: the staged builders emit stable JSON envelopes such as `grafana-utils-sync-summary`, `grafana-utils-sync-plan`, `grafana-utils-sync-apply-intent`, `grafana-utils-sync-source-bundle`, `grafana-utils-sync-preflight`, `grafana-utils-sync-lock`, and `grafana-utils-sync-audit`, each with fixed summary and lineage metadata that later stages validate.
  - Shortest modification path:
    - Change local resource shape or compare/apply semantics: start in `rust/src/commands/sync/workbench.rs`.
    - Change Grafana request mapping or live endpoint handling in `rust/src/commands/sync/live.rs` and `rust/src/commands/sync/transport/`.
    - Change command routing or live-vs-local selection: start in `rust/src/commands/sync/cli.rs`.
    - Change staged lineage/review metadata: start in `rust/src/commands/sync/staged_documents.rs`.
    - Keep offline contract tests in `rust/src/commands/sync/rust_tests.rs` and request-backed live tests in `rust/src/commands/sync/live_rust_tests.rs`.

- `rust/src/commands/datasource/mod.rs`
  - 由 `runtime.rs` 分派清單、瀏覽、匯出、匯入、比對、計畫與異動操作。
  - `run_datasource_cli` 先 normalize 再 build client，接著進入對應 handler。

### 2.3.1 Ownership map: facade vs contract vs renderer/state-machine

- Facade / orchestrator：
  - `rust/src/cli/mod.rs`
  - `rust/src/commands/dashboard/mod.rs`
  - `rust/src/commands/access/mod.rs`
  - `rust/src/commands/datasource/mod.rs`
  - `rust/src/commands/sync/mod.rs`
  - 這些檔案應維持在「command topology、normalize、client/request wiring、top-level dispatch」層級，不承接細部資料契約或 renderer 細節。
  - 如果 facade 開始持有穩定 envelope、跨模組 shape 或 workflow 規則，就把那段邏輯下放到專屬 contract / submodule。
  - 如果單一 facade 或 runner 開始同時處理 local/live 分流、auth materialization、輸出格式、TUI fallback，優先拆成 `dispatch`、`auth_materialize`、`run_*` 或 `*_render` 類子模組，不要繼續往 root 塞分支。

- Typed contract / shared model：
  - `rust/src/commands/dashboard/inspect_summary.rs`, `rust/src/commands/dashboard/inspect_report_model.rs`
  - `rust/src/commands/dashboard/reference_models.rs`
  - `rust/src/commands/dashboard/inspection/dependency_contract.rs`
  - `rust/src/commands/sync/workbench.rs`, `rust/src/commands/sync/staged_documents.rs`, `rust/src/commands/sync/bundle_alert_contracts.rs`
  - 這些模組定義跨流程要穩定的中介文件、summary/report 形狀、或 staged contract，改動時要先想 downstream render/tests 是否跟著變。
  - 優先使用 repo-owned typed envelope 或明確 struct，避免在流程之間傳遞 ad hoc map / loosely typed blob。

- Renderer / presentation：
  - `rust/src/commands/dashboard/inspect_render.rs`, `rust/src/commands/dashboard/inspect_dependency_render.rs`, `rust/src/commands/dashboard/inspect/governance/render.rs`
  - `rust/src/commands/dashboard/browse/render.rs`
  - `rust/src/commands/sync/review_tui.rs`, `rust/src/commands/sync/audit_tui.rs`
  - 這些模組主要擁有 text/table/TUI 的可見輸出，不應反向擴張成新的 workflow owner。

- State machine / interactive workbench：
  - `rust/src/commands/dashboard/import_interactive_state.rs`
  - `rust/src/commands/dashboard/inspect_workbench/state.rs`
  - `rust/src/commands/dashboard/import_interactive*.rs`
  - `rust/src/commands/dashboard/inspect_workbench/`
  - 這些模組承接互動式模式的 state、事件處理、view-model 與畫面分工；如果變更只影響 TUI 互動，不應先從 facade 改起。

### 2.3.2 Cross-module relationships maintainers usually need first

- `datasource` 沒有自建 auth/client stack；它直接重用 `dashboard` 匯出的 `build_auth_context`、`build_http_client`、`build_http_client_for_org` 與 `CommonCliArgs`。
- `sync` 是跨 resource 的 staged contract layer，不直接重做各 domain 的 parser；它依賴 `alert_sync`、`datasource_provider`、`datasource_secret` 這些 crate-private assessment helper。
- `dashboard` 是目前最大也是最容易失焦的 domain：`mod.rs` 只應保留 facade/re-export/dispatch，`inspect_*`、`import_interactive_*`、`governance_*`、`browse_*` 則各自維持子系統邊界。
- `access` 的 auth scope 有刻意分流：org 管理走 `build_http_client_no_org_id`，user/team/service-account 流程則維持一般 org-aware client 路徑。

### 2.4 Domain 子模組（實作重點）

- `rust/src/commands/dashboard/`：`cli_defs`, `export`, `files`, `governance_gate`, `governance_gate_tui`, `help`, `impact_tui`, `import`, `inspect`, `inspect_analyzer_*`, `inspect_governance`, `inspect_live`, `inspect_live_tui`, `inspect_query`, `inspect_render`, `inspect_report`, `inspect_summary`, `list`, `live`, `models`, `export_prompt`, `topology`, `topology_tui`, `validate`, `vars`；typed inspect summary/report contract surfaces are split across `inspect_summary.rs` and `inspect_report_model.rs`.
- `rust/src/commands/alert/`：`cli`, `client`, `list`, `export`, `diff`, `import_diff`, `project_status`, `support`, `sync`。
- `rust/src/commands/access/`：`cli_defs`, `org`, `pending_delete`, `render`, `service_account`, `team`, `user`。
- `rust/src/commands/sync/`：`audit`, `audit_tui`, `bundle_alert_contracts`, `bundle_inputs`, `bundle_preflight`, `cli`, `json`, `live`, `preflight`, `review_tui`, `staged_documents`, `workbench`；typed apply/live contract boundaries are split across `live.rs`, `staged_documents.rs`, and `workbench.rs`.
- `rust/src/commands/datasource/diff/mod.rs`：diff 合併/欄位對齊與結果摘要模型。
- `rust/src/grafana/http.rs` 負責 URL、HTTP 傳輸及錯誤對映。一般無 body 的 GET 碰到 429 時合計最多三次，遵守兩秒內的 Retry-After 秒數。過長或無法解析就回報 429。寫入和單次請求模式不套用這項重試。
- `rust/src/common/mod.rs`：錯誤型別、訊息、解析工具與共用 helper。

補充維護心法：

- 如果模組名稱帶 `render`、`report`、`summary`，先假設它是 presentation 或 typed-output boundary，不是 command owner。
- 如果模組名稱帶 `state`、`workbench`、`interactive`、`tui`，先假設它承接互動流程或畫面狀態，不是核心 API contract。
- 如果模組名稱帶 `dispatch`、`auth_materialize`、`run_*`，先假設它是 facade 瘦身後的 command handoff，不應再往裡塞資料 contract 或 renderer。
- 如果要找「真正的入口」，先回到各 domain 的 `mod.rs` 或單檔 facade（如 `alert/mod.rs`, `datasource/runtime.rs`）。

### 2.5 Contract 與 test split

- `dashboard summary` 與相關 dependency/policy review flows 的主要 inspection contract 落在 `rust/src/commands/dashboard/inspect.rs`, `rust/src/commands/dashboard/inspect_query.rs`, `rust/src/commands/dashboard/inspect_live.rs`, `rust/src/commands/dashboard/inspect_live_tui.rs`，typed summary/report boundary 則分別在 `rust/src/commands/dashboard/inspect_summary.rs` 與 `rust/src/commands/dashboard/inspect_report_model.rs`。
- `dashboard summary` 的回歸測試主要落在 dashboard summary / inspection 相關 Rust test modules，parser/help 類變更則仍跟著對應的 `*_cli_defs.rs`。
- `sync` 的主要 contract 落在 `rust/src/commands/sync/mod.rs`, `rust/src/commands/sync/cli.rs`, `rust/src/commands/sync/live.rs`, `rust/src/commands/sync/json.rs`, `rust/src/commands/sync/bundle_inputs.rs`, `rust/src/commands/sync/staged_documents.rs`, `rust/src/commands/sync/workbench.rs`。
- `sync` 的回歸測試主要落在 `rust/src/commands/sync/cli_rust_tests.rs` 與 `rust/src/commands/sync/rust_tests.rs`。

## 3) 執行資料流（可複製做 debug）

### Dashboard 備份、分享與匯入

1. `cli/dispatch.rs` 將 `dashboard export` 與 `export dashboard` 交給 `commands/dashboard/command_runner.rs`。以下檔名皆相對於 `commands/dashboard/`。
2. `export.rs` 處理備份，`export_resource.rs` 加入選用的原生資源。`export_share.rs` 處理 `--dashboard-uid` 的單張檔案。Classic 的 UI 匯入資料由 `export_prompt/` 處理，v2 有獨立的查詢對應邏輯。
3. `import/auto.rs` 檢查輸入目錄、索引和命名空間。同時具備 raw 與 v2 時，Classic 專用參數會選擇 raw，其他情況先探測 v2 集合。只有集合 404 允許退回同一份備份的 raw。
4. `import/datasource_mapping.rs` 只改記憶體中的固定引用。`import/validation_dependencies.rs` 檢查相依項目。`import/dry_run.rs` 與 `import/apply_live.rs` 負責 Classic 預覽和寫入，原生 v2 參見 `import/resource_v2.rs` 和 `import/resource_v2_apply.rs`。
5. `import/compare.rs` 預設比較原始備份。Classic diff 與匯入共用 `datasource_mapping.rs` 的固定 UID 對應。`--ignore-version` 只忽略頂層版本。Classic 更新在內容及資料夾一致時略過寫入。獨立的預覽不會鎖定下一次匯入的版本。

### Alert 命令流（以 `grafana-util alert import` 為例）

1. `cli` 命令轉為 `AlertCliArgs`。
2. `alert::run_alert_cli` 判斷輸入欄位，進入 import 路徑。
3. `alert` module 組裝 auth context，建立 `GrafanaAlertClient`。
4. client 與 import handler 透過 `http` 取得 API 回應並進行檔案格式化。

### Access 命令流（以 `grafana-util access user list` 為例）

1. `cli` 命令轉為 `AccessCliArgs`。
2. `run_access_cli` `normalize_access_cli_args`。
3. 依 `AccessCommand::User/Team/ServiceAccount` dispatch 到 `run_access_cli_with_request`。
4. 進入 `access_user|team|service_account` 子模組做實際 API 列表或 CRUD。

### Datasource 命令流

1. `cli` 命令 -> `DatasourceGroupCommand`。
2. `run_datasource_cli` 呼叫 `normalize_datasource_group_command`，處理輸出格式 alias。
3. 依操作分流到 `list/`、`import/`、`export/`、`diff/`、`plan/` 或 `mutation/`。
4. list 直接輸出；export 產生 `datasources.json` 與 index/manifest；import/diff 依錄入 metadata 與 live records 驗證。

## 4) 關鍵設計意圖（不只是概念，是真實維運規範）

- 命令可讀性優先於「壓縮重構」：`cli`/domain 分層清楚時，help text、deprecation alias、parser 改動最不容易破壞執行邏輯。
- 測試友善性：
  - Domain runner 提供「注入 client 或 request function」版本，能用測試替代網路行為。
  - 重要 parser 行為有 `*_cli_defs` + `*_rust_tests.rs` 覆蓋。
- 向後相容優先：legacy alias 與 namespaced command 在 `cli/mod.rs`、`cli/dispatch.rs` 集中管理，降低散落修改風險。
- 模組邊界不混：transport 由 `http`/`common` 做；parser 規格在 `*_cli_defs.rs`；執行路由在 domain runner；IO/輸出集中在子模組。

## 5) 你要改某條命令時，建議改哪一層

- 新增/調整 CLI 旗標：
  - 先改 `*_cli_defs.rs`（例如 `commands/dashboard/cli_defs.rs`）
  - 再看 `cli/mod.rs`、`cli/dispatch.rs` 是否需要 alias/command 樹更新
  - 最後補 parser/help/錯誤訊息對齊測試
- 改 dashboard summary / inspection artifact 相關 contract：
  - 先看 `dashboard/mod.rs`，再往 `dashboard/inspect.rs`、`dashboard/inspect_query.rs`、`dashboard/inspect_live.rs`、`dashboard/inspect_live_tui.rs` 分流。
- 改 sync contract 或 live plumbing：
  - 先看 `sync/mod.rs`，再按責任拆到 `sync/cli.rs`、`sync/live.rs`、`sync/json.rs`、`sync/bundle_inputs.rs`、`sync/staged_documents.rs`。
- 改 dashboard import interactive workbench：
  - 先看 `dashboard/mod.rs` 確認入口；
  - 狀態/鍵盤事件優先看 `import_interactive_state.rs`；
  - live review/diff 組裝優先看 `import_interactive_review.rs`；
  - local artifact/context loading 優先看 `import_interactive_loader.rs`；
  - TUI layout/context pane 優先看 `import_interactive_render.rs` 與 `import_interactive_context.rs`。
- 改 access auth scope 或 request shape：
  - 先看 `access/mod.rs` 的 `run_*_access_cli` 與 request helper；
  - parser/flag 再回 `access/cli_defs.rs`；
  - resource-specific workflow 再進 `user.rs`、`team.rs`、`service_account.rs`、`org.rs`。
- 改 datasource import/export/diff contract：
  - 先看 `datasource/runtime.rs` 的 normalize/dispatch；
  - import/export record shape 進 `datasource/import_export.rs`；
  - live/export compare semantics 進 `datasource/diff/`；
  - add/modify/delete payload 與 dry-run 呈現則進 `datasource/mutation/`。
- 改單一命令流程：
  - 只改對應 domain orchestrator（如 `dashboard/mod.rs` 或 `alert/mod.rs`）中的 dispatch + runner。
- 改 API 呼叫/傳輸：
  - 先看 `http.rs` 是否有可複用封裝；
  - 有限域特例改在 domain 子模組 handler。
- 改輸出格式：
  - dashboard/list/import/diff 常在 `rust/src/commands/dashboard/list.rs`, `rust/src/commands/dashboard/export.rs`, `rust/src/commands/dashboard/import/mod.rs`, `rust/src/commands/dashboard/export_prompt/mod.rs`, 以及 `datasource` 對應輸出路徑修改。
- 加新 domain：
  - 先定義 CLI 入口（`*_cli_defs.rs`）
  - 再加 runner 分派（`cli/mod.rs`、`cli/dispatch.rs`）
  - 最後加 domain orchestrator 與子模組。

## 6) 常見維運風險與紅旗（先看這裡）

- 避免在 `cli/mod.rs`、`cli/dispatch.rs` 新增 domain 判斷邏輯（破壞 dispatch 可測試性）。
- 避免直接把 API 欄位轉換放進 `run_cli` 或 `run_*_cli`（應放在 handler 專屬模組）。
- legacy alias 不能隨意刪除；需保留 fallback 覆蓋路徑並更新 `help text`。
- 資料輸出格式旗標衝突（`--table`, `--csv`, `--json`）要保持單一路徑規則。
- 跨 domain 共用常數要放在各 domain module 的 `pub const`，不要散在 handler 實作內聯。
- 註解只應補足邊界、意圖或不直觀行為；如果只是重述控制流程，先刪再看程式是否已經足夠清楚。

## 7) 快速驗證指令（維護 SOP）

### 單純語法/邏輯

- `cargo test --quiet`
- `cargo test -- --ignored`（若套件有 ignored case）

### rustdoc 可讀性

- `cargo doc --no-deps --document-private-items`
- `rg -n "run_.*_cli|dispatch_with_handlers|normalize_.*command" rust/src`
- `python3 scripts/rust_maintainability_report.py --root rust/src`

### 行為變更時

- 新命令/旗標新增前：先跑 `cargo test --quiet`
- 加入輸出變更後：補對應測試，特別是 `*_rust_tests.rs` 中的 parser 或 formatter 行為

## 8) 維護節點參考（Rust）

- 新增/調整命令：先看 `cli/mod.rs`、`cli/dispatch.rs` 的統一 topology，再更新 `commands/<domain>/mod.rs` 的 runner。
- 新增/調整 dashboard live inspect：優先看 `dashboard/mod.rs` 再往 `dashboard/inspect_live.rs` 與 `dashboard/inspect_live_tui.rs` 分流。
- 新增/調整 dashboard query analysis：優先看 `dashboard/mod.rs` 再往 `dashboard/inspect.rs` 與 `dashboard/inspect_query.rs` 分流。
- 新增/調整 dashboard summary / inspection artifact 資料契約時，先對齊這條最短修改路徑：
  - input contract：`dashboard/inspect_live.rs` 先把 live fetch 轉成與 offline inspect 相同的 raw export tree；`dashboard/inspect.rs` 假設輸入已包含 `export-metadata.json`、`index.json`、folder inventory、datasource inventory 與 dashboard JSON。
  - normalized internal model：`ExportInspectionSummary`、`ExportInspectionQueryReport`、`QueryAnalysis`，以及 governance document rows 是 downstream renderer 與跨路徑回歸測試的共同中介形狀。
  - output contract：`inspect_summary.rs` 與 `inspect_report_model.rs` 負責 typed summary/report document boundary；`inspect_governance.rs` 與 `inspect_render.rs` 分別擁有 governance 與 text-table-json 的輸出形狀。
  - shortest modification path：改 query extraction 就看 `inspect.rs` + `inspect_query.rs`；改 live staging 就看 `inspect_live.rs`；改輸出形狀就看 summary/report/governance/render 模組；改回歸測試先看 `inspect_live_rust_tests.rs`，再看 `dashboard_rust_tests.rs` 中跨路徑 contract case。
- 新增/調整 sync live/apply boundary：優先看 `sync/mod.rs`，再分別調整 `sync/cli.rs`、`sync/live.rs`、`sync/json.rs`、`sync/bundle_inputs.rs`、`sync/staged_documents.rs`、`sync/workbench.rs`。
- 改 parser：先改對應 `*_cli_defs.rs` 再補 test。
- 改輸出：優先對應子模組的 render/report 檔案。
- 需改 transport：優先 `http.rs` 與 `common.rs`。
