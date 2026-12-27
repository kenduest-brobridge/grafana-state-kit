# 工程師日常操作簡化 S1–S7

2026-12-26。沿用 [資源路線](2026-12-26-resource-roadmap.md) 的寫入保護和既有 dev 工作。限本機合成資料，不碰現有 Grafana，不提交或發布。

## 偏好查詢與匯出目錄 · 2026-12-26

延續資源路線 P3.4，先選穩定 v1 preferences。限查詢可見物件的識別資料，禁止直接輸出個人設定、擴大匯出／匯入白名單或自動降級。其他高風險類別維持原決議。

- [x] Preferences 已支援 kinds、describe、list、get。僅公開名稱、命名空間及版本等識別資料。匯出、匯入拒絕此種類。
- [x] 修正 Alert 切換工作目錄後相對索引錯置和 Dashboard 匯出目錄名為 raw 時重複拼接。必須保留原目錄前綴，未開放任意搬移、改名或跳過清單驗證。
- [x] 三項先失敗後通過。89 項聚焦測試與 2193 項 Rust 測試通過、1 項忽略。`cargo build --locked --bin grafana-util`、`make quality-rust`、`make man html`、文件入口、AI 工作流程、man/html、架構與輸出合約檢查、14 項 Python 文件測試、`git diff --check` 通過。架構仍有五項檔案長度警告。

以實際 CLI 和合成 HTTP 端重現上述兩種備份情境，切換工作目錄後相對與絕對路徑皆可 diff 及 import --dry-run。多檔與符號連結測試均於發出請求前拒絕。偏好查詢另以四版真實隔離容器驗收，見 [資源路線](2026-12-26-resource-roadmap.md)。暫存腳本及紀錄在 `/tmp/codex/grafana-utils/check/20261226T124332Z-reads/`，系統可清除。

## 即時檢查範圍與預覽檔復原 · 2026-12-26

Ken 指示繼續處理未完項目。AGY、Claude 官方工具以抽象情境獨立審查，均支持只列出本次檢查、明確指定的檔案不可忽略。保留目前 JSON 欄位、狀態類型和退出碼規則。

- [x] live 預設 Dashboard、Datasource、Alert、Access。任一對應輸入啟用 Sync 或 Promotion，依實際範圍計數；保留 staged、失敗和阻擋判斷。
- [x] 預覽檔缺失指出路徑與重建方式，明確指定不回退，保留 I/O 分類。不得自動產生或套用。
- [x] 實際 CLI 驗證四／五／六項、讀取異常、預覽復原、舊參數和文件。提示 CI 使用者按領域識別碼核對範圍。

### 驗證結果

- 修改前兩項測試重現固定計六項與錯誤缺檔名。修改後 43 項聚焦測試通過。實際 `grafana-util status live` 和 `status overview live` 以隔離模擬端驗收，四項均正常即 ready。單一流程五項、雙流程六項。空物件仍 partial、明確阻擋仍 blocked、401／403／500 仍 partial。CI 需檢查 `domains[].id` 和狀態，不能只看退出碼或假設固定六列。
- 檔案缺失、無效 JSON 與陣列在查詢前退出 1 並指出檔名。工作區缺檔在 `--preview-file`、舊 `--plan-file` 和 `--live` 下均未回退、零請求。另以合成資料重建預覽並產生本機執行意圖。未實際寫入 Grafana。
- `cargo build --locked --bin grafana-util`、`make quality-rust`（2191 通過、1 忽略，fmt、Clippy）、`make man html`、文件入口、AI 工作流程、man/html、架構、輸出合約及 14 項 Python 文件測試通過。五項檔案長度警告仍在。暫存腳本與紀錄位於 `/tmp/codex/grafana-utils/check/20261226T122605Z-scope/`，沒有重跑真實 Grafana。

## 日常狀態判斷 · 2026-12-26

- [x] 追加盤點：兩方再次獨立審查，建議將 staged Dashboard 多來源和掃描內未引用的已知來源改為提示。已核對 inspect.rs 的 unique_datasources 與 reference_count 定義。保留清單細節、既有匯入驗證與目標保護。

AGY、Claude 官方 CLI 在空目錄分別審查抽象案例，均建議選用功能只留統計、未知路由與讀取失敗分開。定案如下。

- [x] Rust live Alert 移除獨立／部分綁定規則與面板的門檻。無法確認 policy 時以警告提示，無聯絡點仍提示。保留讀取失敗與錯誤診斷。
- [x] live、staged 移除未用通知範本、靜音時段、無預設資料來源的警告。保留多重預設、具體缺件、存取失敗及寫入檢查。
- [x] 先重現再測 CLI、聚合結果、雙語文件和回歸。保留原結構與退出碼，不新增 CI 旗標。空清單沿用 partial，因各領域對無資料的定義不同，本輪不全面改為 ready。

### 結果與未決項

- 先重現 7 項 Alert／Datasource、1 項 policy 404 和 3 項 Dashboard 判斷差異。修正後 171 項聚焦測試通過。保留 JSON 欄位與 signalKeys。原先依賴舊 blocker 或 warning 的 CI 需改查實際清單或相應 warnings。
- `grafana-util status live --output-format json` 兩組隔離 Access 回應各跑八例。獨立和混合告警 ready，policy 404 僅提示，401／403／500 及異常規則 JSON 均 partial、live-read-failed 並優先顯示錯誤，空規則 partial-no-data。讀取報告退出 0，CI 須看結果欄位。未驗證通知送達。
- `grafana-util status staged --dashboard-export-dir raw --output-format json` 使用兩個來源和一個掃描內未用來源，dashboard ready、兩項提示、零阻擋。Access 未讀取、Datasource 匯入 wouldBlock、Sync 機密及套件錯誤都保留既有判斷。
- 後續決議已執行，見上方「即時檢查範圍與預覽檔復原」。原始重現為四個即時領域均 ready，Sync、Promotion 無輸入卻造成整體 partial。
- `cargo build --locked --bin grafana-util`、`make quality-rust`（2188 通過、1 忽略，fmt、Clippy）、`make man html`、文件入口、AI 工作流程、架構、輸出合約、man/html 一致性及 14 項 Python 文件測試通過。架構檢查保留五個檔案長度警告。首次文件檢查碰到 CLI 尚在建置，建置後重跑通過。僅合成 HTTP 與本機檔案，未連真實 Grafana。腳本與紀錄暫存於 `/tmp/codex/grafana-utils/check/20261226T102311Z-status/`。

## 工程師情境驗收 · 2026-12-26

AGY 和 Claude 官方 CLI 分別在空目錄審查抽象情境。共同優先檢查匯出路徑直通比較與匯入、缺確認的非互動安全、錯誤後的下一步。採用真實二進位搭配隔離模擬端，記錄操作數、退出碼、請求和多餘步驟。這是命令情境驗收，沒有真人受試者。先重現再修正，不猜環境、不擴大既有寫入權限、不改成功輸出或替舊腳本自動核准。

- [x] 初次連線、儲存 profile、查詢清單與識別資源。
- [x] Dashboard、Datasource、Alert 由匯出一路比對至預覽，測試正常與混合路徑。
- [x] 錯誤復原、非互動、批次確認、冪等與分享檔保護。保留既有目標及確認規則。
- [x] 比較修改前後的 CLI，回歸測試與雙語文件。

### 情境結果與決策

| 情境 | 重現與修正 | 本機驗收 |
| --- | --- | --- |
| 首次設定 | 舊首頁用不支援的 `--name`、缺 URL，手冊混用環境變數與秘密儲存。改用 `config profile add dev --url … --token-env GRAFANA_API_TOKEN`，再 `config profile validate --profile dev --live`。 | 空 HOME 無 URL 預設，依首頁順序成功。只查一次 health，無法由此推論資源權限。同資料下 status live 送出 15 次請求，因告警沒連面板顯示 blocked，退出 0。 |
| 查一張面板 | 清單已有 UID，原需兩個旗標和檔案。新增 `dashboard get cpu` 直接輸出 JSON。 | 和舊語法存檔內容相同。重複指定同一檔案退出 1、零請求。 |
| 單組織匯出 | 原本 Dashboard 重複拼接相對路徑或誤判多組織，Alert 要另選 raw。修正目錄辨識及清單核對。 | 三類一般匯出各跑 `diff DIR`、`import DIR --dry-run`，同一路徑由 2/6 到 6/6。舊 raw 可用。Dashboard 舊匯出→新匯入→再匯出內容相符，略過伺服器 ID。 |
| 混檔及拒絕 | Dashboard、Alert 的 raw 下各加一份舊 JSON。 | 根目錄預覽與直接匯入皆退出 1、零請求。清單核對路徑，不驗證內容。搬動目錄導致索引失效時先核對檔案再明確指定 raw。缺核准、缺密值、分享檔及重複輸出保護保留。 |

- `make quality-rust` 通過（2186 通過、1 忽略，含 3 項 journey 回歸，fmt、Clippy）。`cargo build --locked --bin grafana-util` 和 `make man html` 成功。文件、AI 工作流程、man/html 一致性、架構、輸出合約檢查和 14 項 Python 文件測試通過。架構仍有五個檔案長度警告。
- 證據暫存於 `/tmp/codex/grafana-utils/check/20261226T100526Z-ux/` 的腳本與 logs。僅本機 HTTP 模擬，沒有重跑真實 Grafana 版本矩陣。未測所有目錄命名、移動或多組織組合。
- 獨立告警判斷與預覽檔缺失提示已分別在「日常狀態判斷」與「即時檢查範圍與預覽檔復原」完成。

## S5–S7 定案 · 2026-12-26

AGY、Claude 官方 CLI 在獨立空目錄只收到抽象方案。兩方建議用產物類型阻止誤寫、分層說明進階功能，並先鎖定介面再合併重複邏輯。採用既有格式標記、目錄結構和資源驗證，保留官方分享格式與舊腳本。未標記且與正常匯入格式相同的檔案無法單靠內容辨認來源，不新增強制 manifest、警告噪音或核准步驟。

- [x] S5 整理備份、遷移、分享和唯讀清單用途，補上可識別分享檔的匯入防護，核對密鑰佔位及摘要保護。
- [x] S6 統一進階入口和雙語指引，保留舊指令、明示寫入及 CI 防護。
- [x] S7 以特徵測試收斂重複檔案寫入與輸出處理，保留排序、格式、換行和退出碼。驗證舊版與新 CLI、本機合成資料、完整 Rust 和文件檢查。不動正式環境。

### S5–S7 驗證與限制

- S5 [產物與還原對照](../docs/commands/zh-TW/export.md)。dashboard 匯入依內容拒絕包在 dashboard 內的 Classic __inputs、帶有 grafana.app/export-label 或 grafana.app/export-datasource-name 的 v2 查詢及 resource-review 摘要。無標記的分享檔不能可靠辨認，不保證所有分享檔都會被阻擋。保留 Grafana 格式及舊備份，不按檔名猜測。密鑰佔位沿用既有解析。
- S6 [進階操作](../docs/commands/zh-TW/workspace.md) 收納政策、稽核、套件與跨環境檢查。保留 dashboard policy、workspace ci 與原有確認。核對生成後的 export、workspace ci 手冊均存在。
- S7 共用 dashboard 還原輸入檢查及一般 JSON、Dashboard、Alert、Datasource YAML 的檔案寫入。未指定覆寫時用 create_new 排除存在檢查與寫入間的競爭，拒絕懸空符號連結。保留不同序列化、錯誤類型及特殊私密檔案流程。未改為交易式批次或提供寫入中斷回復。
- 修前 `cargo test --lib artifact_guard` 三項失敗，修後連同說明測試四項通過。`cargo build --locked --bin grafana-util` 和 `make quality-rust` 通過，2183 項通過，1 項手動 macOS Keychain 測試忽略。Clippy、格式及 git diff --check 通過。
- 新舊 CLI 搭配短效本機 HTTP 模擬端，三類錯誤輸入 × 自動或明示格式 × 預覽或執行共 12 組，皆在連線前拒絕。密鑰缺失只發 GET。Classic raw 舊版匯出、新版預覽、還原、再匯出，排除數字 id 後內容一致。v2 外部分享 JSON、告警範本 YAML、資料來源 provisioning YAML 位元相同。三類資源六組 diff/import dry-run 的 stdout、stderr、退出碼、請求一致。未重跑真實 Grafana 容器或實際部署。
- `make man html` 產生 91 份手冊與 293 份 HTML，quality-docs-surface、quality-ai-workflow、man-check、html-check、quality-architecture、quality-output-contracts 和 14 項文件測試通過。架構檢查仍有 5 個既有過長檔案，auto.rs 本輪增加測試。暫存驗證紀錄在 `/tmp/codex/grafana-utils/check/20261226T095131Z-s567`，系統可清除。

## S1–S4 審查定案

AGY、Claude 官方 CLI 在各自空目錄審查抽象設計，兩者都指出路徑歧義、破壞自動化輸出、摘要誤作備份和隱藏寫入確認。採用互斥輸入、保留既有輸出與退出碼、明示寫入和能力邊界。Claude 提議全面拒絕摘要 diff，AGY 建議改用 list/get。保留現有可比較的摘要欄位和命令，另提供 summary 入口，說明盲點。不同意自動核准或假裝所有資源都支援完整匯入。

- [x] S1 首頁、根說明與各組說明以工作任務為主。區分查詢、備份、寫入與選用 CI。
- [x] S2 Dashboard、Datasource、Alert 的 import/diff 可接位置路徑，舊旗標保留，衝突拒絕。統一 JSON 選法，不改預設。
- [x] S3 Alert 提供 list 與 plan PATH --save-plan FILE，保留明示批准。批次沿用 preview --save-plan 和 apply --live，避免新增另一套流程。
- [x] S4 對照真實資源能力，補齊一致查詢、摘要和說明入口。保留各種格式與還原限制，避免新增空殼命令。

## 交付與驗證

- S1 更新 README、雙語文件首頁、命令速查和 man 入口。保留選用的 review-first 批次流程。S2 的六組命令都可直接接路徑，或單獨使用原旗標，匯入預覽加 `--dry-run --output-format json`。修正 dashboard 原有空預設路徑造成 `--local` 被拒絕，保留工作區解析。
- S3 舊 CLI 的 `alert preview` 是 `preview-route` 縮寫，保留其語意。使用 `alert plan ./alerts/desired --save-plan plan.json`，計畫另存於輸入目錄外，仍需明示 `--approve`。告警及批次計畫共用拒絕覆寫和 Unix 0600 建檔，原本在 umask 022 為 0644。舊檔權限不變。
- S4 [資源能力對照](../docs/commands/zh-TW/index.md) 列出可用操作。新增 `alert list`、`status resource summary`，沿用原 API 和輸出。未擴大寫入種類。
- 修前 `cargo test --lib engineer_` 兩項皆失敗，修後兩項通過。`cargo build --locked --bin grafana-util`、`make quality-rust` 通過，2179 項通過，手動 macOS Keychain 測試 1 項忽略。格式、Clippy 和 git diff --check 通過。
- 實際 CLI 對短效 HTTP 模擬端比對修前修後六組 diff 和 import dry-run，stdout、stderr、退出碼及請求相同。衝突路徑在連線前拒絕。驗過告警清單、存計畫、拒覆寫、未確認套用與摘要誤匯入。沒有對真實 Grafana 寫入，本輪未重跑版本容器。
- 重建 man、HTML。quality-docs-surface、quality-ai-workflow、man-check、html-check、quality-architecture、quality-output-contracts 及 14 項文件產生測試通過。架構檢查仍有五項既有檔案長度警告。
- 暫存審查、合成測試腳本和紀錄在 `/tmp/codex/grafana-utils/check/20261226T092154Z-simple`，系統可清除。
