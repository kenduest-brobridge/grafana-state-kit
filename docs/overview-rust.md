# Grafana Utils Rust Architecture for Maintainers

這份文件是 `rust/` crate 的工程維護導覽，說明模組邊界、端到端資料流、設計風險與最短修改路徑。

> [!NOTE]
> 本文以尚未發布的 v0.15.0 為準。`dashboard import` 預設預覽，`--yes` 只新增缺少的面板，`--overwrite` 會直接寫入。預覽覆寫請用 `--overwrite --dry-run`。`dashboard restore --yes` 只更新既有面板。若使用已發布的 v0.14.0，匯入預覽務必加 `--dry-run`，預覽覆寫則用 `--replace-existing --dry-run`。

若需要專題或上位架構文件，請搭配閱讀：

- `grafana-util status overview` 內部資料流：[Overview 架構](internal/overview-architecture.md)
- 跨 domain 的 project-home 與 status 架構：`docs/internal/project-status-architecture.md`
- 歷史執行計畫與舊快照：`docs/internal/archive/`（已封存，不作為現行維護導覽）

---

## 1) Crate 結構與共用基礎設施

`rust/src/lib.rs` 透過 `#[path]` 將模組名稱對應至 `rust/src/` 下的實體檔案。以下路徑皆以 `rust/src/` 為基準：

| 公開入口 | 對應模組／目錄 | 責任 |
| --- | --- | --- |
| `dashboard`、`datasource`、`alert`、`access` | `commands/dashboard/`、`commands/datasource/`、`commands/alert/`、`commands/access/` | 資源讀寫、格式轉換、差異比對、預覽與修復 |
| `export` | `cli/dispatch.rs` | 將匯出捷徑（`dashboard`、`alert`、`datasource`、`access`）轉交對應領域執行器 |
| `status` | `commands/status/`、`commands/snapshot/`、`commands/resource/` | 即時與本機狀態彙整、Overview、快照封裝與唯讀資源查詢 |
| `workspace` | `commands/sync/`、`commands/resource/import.rs` | 跨資源批次掃描、預覽、計畫套用、打包與單一原生資源匯入 |
| `config profile` | `commands/config/profile/` | Repo 本機設定檔（`grafana-util.yaml`）、連線選擇與憑證儲存 |
| `version`、`completion` | `cli/mod.rs`、`cli/completion.rs`、`cli/dispatch.rs` | 版本資訊輸出與 Bash／Zsh 自動補全腳本 |

### 共用層與非直觀邊界

- **連線與憑證解析（`commands/connection.rs`、`grafana/api/`）**：`commands/connection.rs` 整合 `CommonCliArgs`、Profile、認證標頭與組織標頭（`resolve_connection`、`resolve_profile_connection`），再將解析後的 `GrafanaConnection` 交給 `grafana/api/`。網址優先順序為明確 `--url` > 環境變數 > `--profile`，三者皆缺時拒絕連線；`grafana/api/` 不依賴上層命令流程。
- **HTTP 傳輸與重試（`grafana/http.rs`）**：沒有請求本文的 `GET` 遇到 429 時，啟用重試的用戶端最多送出三次請求。`RateLimitAndGateway` 模式也會重試 502 至 504。若回應帶有 `Retry-After`，只接受兩秒以內的整數秒數。寫入請求不會自動重試。
- **共用工具（`common/`）**：提供錯誤型別、JSON／表格輸出、檔案驗證與復原輔助。`common/import_mode.rs` 集中定義 Dashboard 與 Alert 共用的 `ImportMode`（`Preview` / `Apply`）；`common/recovery.rs` 負責私有復原目錄寫入與驗證；`common/artifact_workspace.rs` 只解析執行編號與路徑，設定讀取與根目錄由 `commands/config/profile/artifacts.rs` 傳入，各命令自行決定省略編號的預設值與更新最新指標的時機。
- **CLI 說明與解析驗證（`cli/`）**：`cli/mod.rs` 組合公開命令樹；`cli/help/flat.rs` 走訪公開 clap 命令樹產生 `--help-flat`；`cli/help/grouped_specs.rs` 整理父命令摘要；`cli/help/routing.rs` 分派一般說明、`--help-full` 與 `--help-schema`；`cli/help/contextual.rs` 依公開解析器產生用法；`commands/dashboard/help.rs` 保留 Dashboard 專用範例。即使說明可顯示，仍須以 `CliArgs::try_parse_from` 驗證實際語法並核對 `cli/dispatch.rs` 分派（回歸測試位於 `cli/tests/help_rust_tests.rs` 與 `cli/tests/parser_surface_rust_tests.rs`）。
- **TUI 外框（`common/tui/shell.rs`）**：詳細內容使用 Ratatui 的 `Paragraph::line_count` 計算換行後列數。升級 Ratatui 時須檢查 `unstable-rendered-line-info`，並驗證有邊框與無邊框視窗。
- **批次與單一流程解耦**：跨資源的 `workspace`（`commands/sync/`）不影響各資源直接匯出與匯入。

---

## 2) 端到端追蹤：一次 Dashboard 匯入流程

以下追蹤 `grafana-util dashboard import`（以及共用同一套管線的 `dashboard restore` 捷徑）從二進位檔入口到寫入、備份與回復提示的完整路徑：

1. **Binary 入口（`bin/grafana-util.rs`）**
   - `main` 先呼叫 `maybe_render_unified_help_from_os_args`，在進入完整分派前直接輸出 `--help-full` 等擴充說明。
   - 其餘參數交給 `cli::parse_cli_from`（語法錯誤由 clap 處理）與 `cli::run_cli`。
   - 執行失敗將錯誤寫入 stderr 後以結束碼 `1` 離開（僅 `dashboard`/`alert`/`datasource diff` 區分有差異的 `1` 與執行失敗的 `2`）。

2. **CLI 解析與統一分派（`cli/mod.rs`、`cli/dispatch.rs`）**
   - `cli/mod.rs` 定義 `UnifiedCommand` 與 `DashboardRootCommand` 等公開命令樹。
   - `cli/dispatch.rs` 的 `route_cli_args` 與 `wrap_dashboard_root` 將位置參數 `path` 轉為 `ImportArgs.input_dir`；若呼叫 `dashboard restore`，則轉換為 `DashboardCommand::Import(args)` 並鎖定 `update_existing_only = true`、`dry_run = !restore.yes`（永不啟用新增面板或建立組織），指定 `--resource-namespace` 時直接切換為 `ResourceV2`。
   - `dispatch_with_handlers` 透過可注入 handler 將 `DomainInvocation::Dashboard` 送進 Dashboard 執行器，使路由契約可離線單測。

3. **Domain 入口與連線組裝（`commands/dashboard/mod.rs`、`command_runner.rs`、`commands/connection.rs`、`import/apply.rs`）**
   - `commands/dashboard/mod.rs` 與 `command_runner.rs` 正規化 `DashboardCliArgs`（呼叫 `ImportArgs::normalize_execution` 使 `dry_run` 與 `ImportMode` 一致），並路由至 `import/apply.rs::import_dashboards_with_org_clients`。
   - `import_dashboards_with_org_clients` 先驗證 datasource 對應選項，透過 `commands/connection.rs` 建立 `AuthContext` 與 `JsonHttpClient`。
   - 指定 `--org-id` 時，`verify_org` 會在存取面板前呼叫 `/api/org` 核對目前組織是否相符；指定 `--use-export-org` 時，則由 `import/routed.rs` 依匯出組織逐一建立 org-scoped client 並核對組織。

4. **寫入模式、輸入檢驗與自動格式偵測（`common/import_mode.rs`、`commands/dashboard/import_policy.rs`、`import/apply.rs`、`import/auto.rs`、`import/single_file.rs`）**
   - `ImportMode::from_cli(dry_run, yes, replace_existing)` 決定 `Preview` 或 `Apply`：`--dry-run` 永遠優先；未帶 `--yes` 或 `--overwrite`（內部欄位為 `replace_existing`）時預設為 `Preview`。`ImportPolicy` 則區分為 `CreateOnly`、`Overwrite`、`UpdateExistingOnly` 與 `MissingOnly`。
   - `import/apply.rs::run_import` 依序執行 `validate_import_common_args`、`import/backup.rs::check_destination`（拒絕多組織還原未帶 `--use-export-org` 的誤用，並檢查備份路徑合法性），以及 `import/single_file.rs::prepare`（將單檔隔離到暫存目錄並保留原始路徑供顯示）。
   - 接著 `import/auto.rs::resolve_auto_import_with_request` 決定格式（Classic 限制由自動偵測與明確指定格式共用）：
     - 盤點輸入目錄並拒絕符號連結與 UI `prompt/` 匯出（含 `__inputs` 或 `__requires`）。
     - 若同時包含 Classic `raw` 與原生 `resource-v2`，使用 Classic 專用參數（如 `--ensure-folders`、`--org-id`、`--use-export-org`）時直接選用 `raw`；否則先以 `GET /apis/dashboard.grafana.app/v2/namespaces/<namespace>/dashboards?limit=1` 探測，**僅有 HTTP 404** 允許退回同份備份的 `raw`，401/403/5xx 或格式異常均直接回報錯誤。
   - `ImportContext::from_validated` 保存選定格式、執行模式、寫入策略與原始輸入。若為 `Preview`，Classic 進入 `import/dry_run.rs` 並由 `import/apply_render.rs` 輸出報告（含 `import/fingerprint.rs` 產生的可選 `ifMatch` 指紋），原生 v2 由 `import/resource_v2_preview.rs` 呈現計畫，皆不觸碰 Grafana 寫入端點。

5. **寫入前檢查（Write Check）（`import/apply.rs`、`import/datasource_mapping.rs`、`import/validation_dependencies.rs`、`import/resource_v2.rs`）**
   - Classic 與原生 v2 的寫入入口皆要求 `context.into_live()?` 取得 `LiveImport`，從型別邊界阻止預覽狀態進入寫入流程。
   - `import/datasource_mapping.rs` 僅在記憶體中套用 `--map-datasource OLD=NEW` 固定 UID 替換，不更動原始備份檔。
   - Classic 透過 `validate_live_import_backend` 核對匯出組織；若為 `--missing-only` 則過濾已存在的 UID；再由 `import/validation_dependencies.rs` 檢查目標資料來源、外掛、Library Panel 與 schema。
   - 若指定 `--if-match` 或互動確認，寫入前會在 `import/apply_live.rs`（或 `import/resource_v2_execute.rs`）重新讀取目標與比對指紋（`import/fingerprint.rs`），偵測到來源或目標變動即於第一筆寫入前停止（獨立預覽不會鎖定目標）。

6. **HTTP 寫入、事前備份與回復（`import/backup.rs`、`import/apply_live.rs`、`import/apply_live_render.rs`、`import/resource_v2_execute.rs`、`grafana/api/dashboard.rs`）**
   - `import/backup.rs` 選擇輸入旁的 `before-*` 目錄，或採用 `--backup-dir` 指定的位置。覆寫既有面板前，先把原有內容存入私有暫存目錄，逐檔讀回驗證後才發布備份。備份失敗就停止覆寫。多組織備份請看 `stage_org` 與 `publish_orgs`。
   - Classic 寫入由 `import/apply_live.rs` 呼叫 `grafana/api/dashboard.rs`（`/api/dashboards/db`）與 `grafana/http.rs`（`CreateOnly` 會移除備份中的版本號避免誤覆寫；更新時內容與資料夾一致則略過為 `no_change`），並由 `import/apply_live_render.rs` 輸出進度與摘要（單檔保留原始檔名）。
   - 原生 v2 由 `grafana/api/dashboard.rs` 組合資源路徑並驗證回應。`import/resource_v2_execute.rs` 透過傳入的請求函式執行寫入，並在寫入前複查經過預覽確認的目標。
   - 批次寫入採循序執行，遇第一筆錯誤立即中止（不自動回滾），於 stderr 列出已完成項目、失敗項目與未嘗試筆數；若有建立備份，會在結束時印出不含 URL 與憑證的 `grafana-util dashboard restore ...` 還原預覽指令。

---

## 3) 各資源的模組分工與限制

- **Dashboard 匯出、比對與盤點（`commands/dashboard/`）**：
  - 匯出由 `export.rs`、`export_batch.rs`、`export_scope/native.rs`、`export_share.rs` 與 `export_prompt/` 分擔：`export_batch.rs` 讓預覽只檢查目的地，正式匯出才建目錄、暫存與執行錯誤回復（多組織頂層索引與各組織一起發布，回復僅處理程式可捕捉的錯誤）；混合匯出先檢查檔名碰撞，僅在需辨識同名檔案的資料夾時預讀原生資源，原生寫檔與索引集中於 `export_scope/native.rs`。
  - `export` 會備份 `permissions.json`，但目前 `import` 與 `restore` 仍忽略權限，只處理 dashboard 與資料夾。
  - `import/compare.rs` 與匯入共用 `datasource_mapping.rs` 的固定 UID 替換，`--ignore-version` 只忽略頂層版本。
  - 盤點與治理分析集中於 `inspect.rs`、`inspect_query.rs`、`inspect_live.rs`、`inspect_live_tui.rs`、`inspect/analyzer/` 與 `inspect/governance/`：`inspect_live.rs` 將線上抓取整理為與離線檢查一致的 raw 樹，中介契約為 `ExportInspectionSummary`、`ExportInspectionQueryReport` 與 `QueryAnalysis`。
- **Datasource（`commands/datasource/`）**：由 `runtime.rs` 正規化並分派至 `list/`、`browse/`、`export/`、`import/`、`diff/`、`plan/`、`mutation/`；連線層直接重用 `commands/connection.rs` 與 `dashboard` 匯出的 auth/client helper。
- **Alert（`commands/alert/`）**：`mod.rs` 與 `cli/` 處理命令正規化與入口路由，核心流程分為 `list.rs`、`export.rs`、`diff.rs`、`import_diff.rs`、`live.rs` 與 `sync.rs`；API 路徑集中於 `grafana/api/alerting.rs`。`OptionalAlertRead` 區分規則、範本與通知政策清單：規則或範本明細回傳 404 時核對清單；規則索引僅供預覽使用；聯絡點清單可在單次預覽或規劃內共用，每筆寫入前仍重新查詢。
- **Access（`commands/access/`）**：`mod.rs` 與 `dispatch*.rs` 分派至 `user.rs`、`org.rs`、`team.rs`、`service_account.rs`；`run_access_cli_with_request` 提供可注入的請求介面供測試使用。Auth scope 刻意分流：`org` 管理使用不帶組織標頭的 client，`user`/`team`/`service_account` 維持組織範圍路徑。四種資源共用解析器預設值，各自檢查指紋、組織建立與成員移除權限。使用者匯入先整批執行 `plan_user`，確認後才建立備份並逐筆寫入，每筆寫入前以 `recheck_user` 複查最新身分與權限（目標變動即停止後續寫入，保留已完成變更；建立帳號、全域身分異動與純數字組織查詢仍讀完整清單）。團隊名稱以 ASCII 不分大小寫偵測衝突、寫入要求完全相同；跨站搬移依名稱尋找目標，還原原站備份還會比對識別碼。
- **Status 與 Snapshot / Resource（`commands/status/`、`commands/snapshot/`、`commands/resource/`）**：`commands/status/mod.rs` 組合契約、即時與離線彙整（`project_status_live.rs`、`staged.rs`）、Overview（`overview/`）、API 能力探測（`capabilities.rs`）與共用時間判斷（`freshness.rs`）。`StagedInputs` 定義於 `commands/status/staged_inputs.rs` 並由 `project_status` 共用；Workspace、Status 與 Overview 各自在入口轉換輸入路徑，輸出格式不影響來源選擇。Status 透過 `datasource` 匯出函式讀取資料來源狀態，資源彙整沿用 Workspace 預檢結果。
- **Workspace（`commands/sync/`）**：對外使用 `workspace`，內部模組名稱保留 `sync`。日常面板匯入不經過這套批次流程。
  1. `input_normalization.rs` 優先採用明確指定的來源。若檔案無法讀取，直接回報錯誤。需要線上資料時，可用 `workspace preview --fetch-live` 讀取目標。
  2. `workbench.rs` 提供 `normalize_resource_spec` 入口，將輸入轉成 `SyncResourceSpec`，保留資源種類、識別資訊、內容與來源路徑。
  3. `staged_documents.rs` 與相關模組處理摘要、計畫和來源紀錄。修改格式時，需一併檢查 `workspace preview` 儲存的計畫能否由 `workspace apply` 讀取。

---

## 4) 責任分層對照與最小修改路徑

### 四層擁有權邊界

| 層級 | 負責模組（相對於 `rust/src/`） | 邊界規則 |
| --- | --- | --- |
| **Facade / Orchestrator** | `cli/mod.rs`、`cli/dispatch.rs`、`commands/dashboard/mod.rs`、`commands/dashboard/command_runner.rs`、`commands/access/mod.rs`、`commands/datasource/mod.rs`、`commands/datasource/runtime.rs`、`commands/alert/mod.rs`、`commands/sync/mod.rs` | 只保有命令拓撲、正規化、client/request 組裝與頂層分派；遇到 local/live 分流、auth materialization、格式渲染或 TUI fallback 時，拆入 `dispatch`、`auth_materialize`、`run_*` 或 `*_render` 子模組。 |
| **Typed Contract / Model** | `commands/dashboard/inspect_summary.rs`、`commands/dashboard/inspect_report_model.rs`、`commands/dashboard/reference_models.rs`、`commands/dashboard/inspection/dependency_contract.rs`、`commands/sync/workbench.rs`、`commands/sync/staged_documents.rs`、`commands/sync/apply_contract.rs`、`commands/sync/bundle_alert_contracts.rs` | 定義跨流程穩定的中介型別與 JSON envelope；異動時須同步檢查下游 renderer 與測試，避免傳遞鬆散的 map。 |
| **Renderer / Presentation** | `commands/dashboard/inspect_render.rs`、`commands/dashboard/inspect_dependency_render.rs`、`commands/dashboard/inspect/governance/render.rs`、`commands/dashboard/browse/render.rs`、`commands/dashboard/import/apply_render.rs`、`commands/dashboard/import/apply_live_render.rs`、`commands/sync/review_tui.rs`、`commands/sync/audit_tui.rs` | 只負責文字、表格、JSON 或 TUI 呈現，不反向持有工作流決策。 |
| **State Machine / Interactive** | `commands/dashboard/import_interactive_state.rs`、`commands/dashboard/import_interactive*.rs`、`commands/dashboard/inspect_workbench/`、`commands/dashboard/browse/`、`commands/dashboard/governance_gate/tui.rs`、`commands/dashboard/topology_tui.rs`、`commands/dashboard/impact_tui.rs` | 承接互動模式的狀態機、鍵盤事件與畫面分割；純互動調整不應從 facade 改起。 |

### 常見改動對應表

| 要修改的行為 | 先看哪裡（`rust/src/`） | 同步檢查與測試 |
| --- | --- | --- |
| CLI 旗標與 parser 定義 | 各 domain parser：`commands/dashboard/cli_defs*.rs`、`commands/access/cli_defs.rs`、`commands/datasource/cli/defs*.rs`、`commands/alert/cli/`、`commands/sync/cli_args*.rs`、`commands/config/profile/cli_defs.rs`、`commands/resource/cli_defs.rs`、`commands/snapshot/cli_defs.rs`、`commands/status/cli.rs` | 必要時更新 `cli/mod.rs`、`cli/dispatch.rs` 與 `cli/help/`；補齊 `cli/tests/help_rust_tests.rs`、`cli/tests/parser_surface_rust_tests.rs` |
| Dashboard 匯入、還原與覆寫保護 | `commands/dashboard/import_policy.rs`、`import/apply.rs`、`import/auto.rs`、`import/backup.rs`、`import/apply_live.rs`、`import/resource_v2*.rs` | `import_interactive*.rs`（若涉及互動）；`import_rust_tests.rs`、`import_edge_*_rust_tests.rs`、`dashboard_resource_v2_import_rust_tests.rs` |
| Dashboard summary、live inspect 與查詢分析 | `commands/dashboard/inspect.rs`、`inspect_query.rs`、`inspect_live.rs`、`inspect_summary.rs`、`inspect_report_model.rs`、`inspect_render.rs` | `inspect_live_rust_tests.rs`、`inspect_query_rust_tests.rs`、`inspect_governance_rust_tests.rs`、`rust_tests.rs` |
| Workspace (`sync`) 契約、計畫與 live 套用 | `commands/sync/cli.rs`、`workbench.rs`、`staged_documents.rs`、`bundle_inputs.rs`、`live.rs`、`transport/` | 離線契約測 `commands/sync/rust_tests.rs` 與 `cli_rust_tests.rs`；live 請求測 `live_rust_tests.rs` |
| Access auth scope 與資源工作流 | `commands/access/mod.rs`、`dispatch*.rs`、`user.rs`、`team.rs`、`service_account.rs`、`org.rs`、`recovery.rs` | `access_cli_rust_tests.rs`、`access_runtime_*_rust_tests.rs` |
| Datasource 匯入、比對與異動 | `commands/datasource/runtime.rs`、`import_export.rs`、`import/`、`diff/`、`mutation/` | `commands/datasource/tests/` |
| HTTP 傳輸與共用錯誤／復原 | `grafana/http.rs`、`grafana/api/`、`commands/connection.rs`、`common/` | `grafana/http_rust_tests.rs`、`grafana/api/tests.rs`、`common/rust_tests.rs` |
| 新增公開 Domain | 先定義領域 parser 與 `commands/<domain>/mod.rs`，再更新 `lib.rs`、`cli/mod.rs`、`cli/dispatch.rs` | 同步更新 CLI surface contract 與對應回歸測試 |

---

## 5) 修改前要檢查的邊界

- 不可在 `cli/mod.rs` 或 `cli/dispatch.rs` 加入 domain 業務判斷，否則會破壞 dispatch 層的離線測試能力。
- 不可將 API 欄位轉換邏輯直接寫進 `run_cli` 或各 domain 的 `run_*_cli` 入口，應下放至對應 handler 或契約模組。
- 不可隨意移除 legacy alias；須保留既有 fallback 路徑並同步更新說明文件與 parser 測試。
- `--table`、`--csv`、`--json`、`--output-format` 等輸出格式旗標衝突檢查須維持單一正規化路徑。
- 跨模組共用的契約常數應集中於對應模組的 `pub const`，避免散落在各處 handler 內聯。
- 註解只補充邊界條件、不變量與非直觀意圖；若只重述控制流程，應簡化程式本身而非保留冗餘註解。
- 執行 `cargo test --test architecture` 檢查直接依賴邊界（該測試依模組宣告與 `#[path]` 解析 `crate`、`self`、`super` 路徑，未追蹤間接別名與巨集展開）。

---

## 6) 驗證指令

以下指令從專案根目錄執行。

```bash
# 只檢查模組相依關係。
cargo test --manifest-path rust/Cargo.toml --test architecture
# 執行完整的 Rust 測試。
cargo test --manifest-path rust/Cargo.toml --quiet
```

```bash
# 產生包含私有模組的 Rust 文件。
cargo doc --manifest-path rust/Cargo.toml --no-deps --document-private-items
# 尋找命令入口與分派函式。
rg -n "run_.*_cli|dispatch_with_handlers|normalize_.*command" rust/src
# 檢查 Rust 模組的維護指標。
python3 scripts/rust_maintainability_report.py --root rust/src
```

變更公開命令、旗標或輸出格式時，同步更新解析、說明文字、命令契約與輸出格式的測試。
