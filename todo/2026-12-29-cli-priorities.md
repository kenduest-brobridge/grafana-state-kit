# 工程師 CLI 改善總表

### 修正與驗收

- Dashboard 單檔中斷也提供比對指令，保留原始輸入，不引用暫存目錄。混合匯出的補建預覽固定已選格式。刪除預覽固定顯示數量並可逐一捲動，不更動確認方式。
- Datasource 跨組織預覽驗證指紋，覆寫前拒絕無效 ID、版本及 readOnly 型別。Access 拒絕錯誤成員欄位、身分歧義及讀取失敗，允許復原原本空白的姓名。Alert 清單拒絕空白 HTTP 回應，保留模板 JSON null，預檢拒絕路徑點段，聯絡點提示限制為安全 UID。
- 正式 CLI 在隔離 Grafana 12.0.0、12.4.18、13.4.1 跑 test-rust-live-import-recovery.py 的 check 和 test-rust-live-alert-recovery.py 的 exercise。另用短效代理中斷 Classic 單檔 POST，執行 stderr 的 dashboard diff，三版都正確識別原始檔案並無第二次寫入。13.4.1 在 60×18 用 Dashboard browse 預覽 25 筆、End 移到末筆、Esc 取消，讀回仍為 25 筆。
- 本機 HTTP fixture 驗證 Access 403、無效成員清單、Alert 204 與點段均無寫入。cargo test --locked -j2 --quiet --no-fail-fast 通過 2481、忽略 1。build、fmt、Clippy 全目標 -D warnings、git diff --check、quality-docs-surface、quality-ai-workflow、man-check、html-check 通過。未跑 Windows、正式環境或遠端 CI。診斷暫存於 /tmp/codex/grafana-utils/review/20261230T050445Z-uncommitted。
## 未提交變更整合審查

- 範圍為 dev 相對 HEAD 的未提交變更和新增檔案，保留原有本機提交。分組審查 Dashboard、Datasource、Access、Alert，主線核對共用備份、操作記錄、HTTP 與 CLI，另檢查 TUI 和文件產物。
- 針對已證實問題補回歸與修正，驗證實際 CLI 和受影響的路徑。不提交、不推送，不使用客戶環境。
## 2026-12-30 持久化新增紀錄

維持 --overwrite 直接寫入，無新增必填參數，不自動刪除遠端資源。

- [x] P1 將新增清單存放在私有狀態目錄，成功時只清除本次清單。
- [x] P1 新增前先同步寫入意圖，回應後記錄確認，區分結果未知。
- [x] P1 隱藏 URL 路徑，提供同站點不同子路徑的識別碼。
- [x] P2 補 Dashboard、Alert、Access 新增中斷實測。
- [x] P2 整理 --yes 說明與 Access 復原操作。
- [x] 四版隔離 Grafana、文件、Rust 驗收與雙 AI 重評。

以 Rust CLI 驗證 Grafana 12.0.0、12.0.10、12.4.18、13.4.1。scripts/test-rust-live-create-interruption.py 和 scripts/test-rust-live-import-recovery.py 覆蓋 Classic Dashboard、Alert rule、Access org、Datasource。每版各類都測第二筆由轉送器注入 HTTP 500 及實際提交後丟失回應時 SIGKILL，共 32 案。均留下首筆確認及第二筆意圖，線上分別一筆及兩筆。另驗證同主機不同子路徑、權限拒寫、成功清理及重試保留舊紀錄。RUST_LIVE_SCOPE=access bash scripts/test-rust-live-grafana.sh 四版適用案例通過，12.0.0 沿用刪組織排除。此輪未重跑完整 smoke，未對所有子型別注入故障。

cargo build --bin grafana-util、cargo test --quiet --no-fail-fast（2466 通過、1 忽略）、cargo clippy --all-targets -- -D warnings、cargo fmt --check、ShellCheck error、make man html quality-docs-surface quality-ai-workflow man-check html-check 通過。直接覆寫不增加步驟，原有告警指紋與成員移除確認仍適用。

兩者僅審閱公開 Help、手冊節錄及去識別實測摘要。依功能／易用／安全 40／35／25% 重算，AGY 8.0／7.0／8.5 得 7.78，Claude 8.8／7.9／8.7 得 8.46。共同建議統一 Access diff 結束碼、減少 --yes 語意差異、補子型別與更新中斷測試，以及提供唯讀核對。紀錄只追蹤新增，不自動回滾。沒有確認的操作仍需查詢線上狀態。

## 2026-12-30 匯入中斷與並行修改

保留 --overwrite 直接覆蓋。只在寫入時自動防護，不增加必要操作。

- [x] Dashboard、Alert、Datasource、Access 新增後以私有 JSONL 記錄已確認識別，stderr 印出暫存位置。成功清除本次紀錄，失敗保留供人工核對，不自動刪除遠端資源。
- [x] Access org import 支援 --overwrite --dry-run --json 和 --if-match @FILE。重跑無異動時列為略過。更新 Help、雙語手冊與 manpage。
- [x] 寫入前重查 Dashboard、Alert、Datasource、Access 目標和相關成員，發現漂移即停。修正 Classic 匯入建立缺少資料夾時只更新快取的問題。
- [x] 四版隔離 Grafana、Rust、文件與 AGY / Claude 重評。

正式 CLI 搭配 test-rust-live-grafana.sh 於 13.4.1、12.4.18、12.0.10 完整通過。12.0.0 沿用下節刪組織與相關重建排除。後續修正組織無異動計數，以 test-rust-live-import-recovery.py 在四版重驗組織預覽、指紋與重跑。另透過本機轉送器在真實資料來源首次讀取後插入另一筆修改，確認拒寫。第二筆注入 500 時清單與線上皆一筆，第二筆已提交但尚未回應時 SIGKILL，清單一筆、線上兩筆。最末請求須讀回，不保證鎖定、完整回滾或暫存永久保存。其他資源未逐一重做兩種新增中斷。

Rust 首輪 Alert apply fixture 在 5 秒監聽期限後收到空輸出，單獨及全套重跑通過，未確定原因。全套 2464 通過、1 忽略。build、fmt、Clippy、文件檢查通過。

AGY 和 Claude 依公開 Help、手冊節錄和去識別驗收摘要評分，未自行讀碼或執行。功能、易用、安全按 40%、35%、25% 加權。AGY 8.4／7.4／7.6 為 7.85。Claude 8.8／7.9／8.3 為 8.36（回覆四捨五入 8.4）。重評後補充 Access diff 結束代碼。後續可評估持久化寫入意圖與確認狀態、辨識同站點不同子路徑而不印出敏感路徑、統整 --yes 說明。

## 2026-12-30 P1～P2 覆寫與回復

維持 Rust CLI 的 `--overwrite` 直接寫入和預設預覽。增加的檢查沿用現有命令，不要求操作員另建審核流程。

- [x] P1 Datasource 既有目標自動備份，驗證重匯及密碼限制。
- [x] P1 Access 四類既有目標自動備份，驗證復原範圍與成員移除確認。
- [x] P1 四類匯入寫入前，在 stderr 列出不含憑證的目的地、範圍與預計影響。
- [x] P2 Datasource 和 Access 可選預覽指紋，驗證輸入及目標漂移拒寫。
- [x] P2 Help 區分本機匯出和遠端寫入，同步雙語操作說明。

AGY 依公開規格撰寫中英文手冊及七頁命令初稿，整合時修正缺項略過、確認旗標與回復限制。跨命令步驟放在 recipes，七份英文 manpage 從命令頁自動產生復原段落。23 組不同範例用正式 CLI 加 --help 檢查參數位置，未以此取代實機測試。

驗收使用隔離容器和 Rust CLI。12.0.10、12.4.18、13.4.1 完整 test-rust-live-grafana.sh 通過。12.0.0 沿用下節刪組織排除，非完整通過。Access 收緊後四版重跑 access 範圍，同樣排除。四版 test-rust-live-import-recovery.py 通過，涵蓋備份拒寫、目標漂移、同 UID 重建、跨組織第二筆變更阻止第一筆寫入、兩組織回復與成員回復。機密僅確認設定仍存在及備份未含測試值，不保證值相同。Rust 全套 2452 通過、1 忽略，最後 Help 252 項、目的地與備份測試 2 項、build、Clippy、fmt、文件及 ShellCheck error 通過。

AGY 和 Claude 依公開 Help、手冊及去識別實測摘要評分，未自行執行。功能／易用／安全採 40／35／25%。AGY 8.0／7.4／7.8，加權 7.74。Claude 8.8／8.0／8.3，加權 8.40。評分後補上隱藏路徑標記及 Access 手冊實例，未重評。保留 URL 路徑遮蔽及直接覆寫。Access 有 team diff 等命令，未採納「完全沒有 diff」的判斷。組織預覽僅文字，指紋解析器可讀 @FILE。後續可評估中斷時新增清單及組織 JSON 預覽。不承諾鎖定、原子回滾或密碼復原。
- [x] Rust 測試、文件檢查及四版隔離 Grafana 驗收，分開記錄 12.0.0 刪除組織限制，再由 AGY、Claude 評分。

## 2026-12-30 統一覆寫

本節取代下方舊版寫入參數。Rust 匯入預設預覽，`--overwrite` 直接寫入，`--overwrite --dry-run` 預覽覆寫。拒絕舊旗標，避免過去的預覽指令變成寫入。還原和只補缺項沿用 `--yes`。

- [x] Dashboard、Alert、Datasource、Access 匯入與 publish、clone-folder、profile add 統一覆寫參數、提示及雙語文件。舊 Python CLI 未改。
- [x] Dashboard、Alert 匯入覆寫前先備份。Dashboard 指紋可選，Alert 仍須指紋。跨組織匯入建立組織及 Access 移除團隊成員另須 `--yes`。Access user、org、service-account 單用 `--yes` 會報錯，team 可單用來新增。修正布林預設值被誤判為明確寫入的問題。
- [x] 正式 CLI 配合短效 Grafana 驗收。12.0.10、12.4.18、13.4.1 完整 `scripts/test-rust-live-grafana.sh` 通過。12.0.0 刪組織 HTTP 500，完整測試失敗，另在短效程序設定 `ORG_DELETE_UNAVAILABLE=1` 排除依賴刪組織的三組案例通過，未放寬原腳本。四版另跑 `test-rust-live-alert-recovery.py` 和 `test-rust-live-write-guards.py` 通過。
- [x] Rust 全套 2431 通過、1 忽略。AGY 和 Claude 首輪皆指出 Access 單用確認旗標可能全部略過，修正後重跑 Access 264 項及四版 `RUST_LIVE_SCOPE=access`，確認拒絕與 team 預覽讀回零寫入，12.0.0 沿用上述排除。Clippy、fmt、ShellCheck error、雙語文件 214 頁、AI workflow、man 及 HTML 檢查通過。

AGY、Claude 依最終公開 Help、去識別化摘要及實測結果評分，未自行執行。按功能 40%、易用 35%、安全 25%，AGY 8.0／6.5／7.0，總分 7.23，Claude 8.5／7.5／7.5，總分 7.90。依使用者決定保留直接覆寫與 Dashboard 選用指紋，不採用 AGY 建議的雙旗標。

- [x] 後續評估 Datasource、Access 覆寫前備份及選用指紋。確認備份失敗時零寫入，標出無法復原的憑證和角色限制。（見上方 P1～P2。）
- [x] 後續改善寫入目標與影響範圍提示，避免輸出憑證。區分本機匯出覆蓋與遠端匯入，說明各資源的復原限制。（見上方 P1～P2。）

## 先前紀錄

2026-12-29，依 dev 工作樹、歷次 AGY 與 Claude 意見、[日常操作驗收](2026-12-26-engineer-cli.md)、[跨版本回放](2026-12-28-replay.md)和[資源路線圖](2026-12-26-resource-roadmap.md)整理。優先處理工程師可能誤判、誤寫或必須手動拆檔的情況。

## 2026-12-30 九分目標與六項改善

六項已實作。使用實際 grafana-util 及短效 Grafana 12.0.0、12.0.10、12.4.18、13.4.1。故障在本機 HTTP 轉送層注入，資料寫入和讀回均使用真實容器。

上次依兩位評審的分項原分加權，功能 8.50、日常易用 8.20、安全 8.25，合計 8.3325。與九分的加權差距分別為 0.20、0.28、0.1875。

| 優先 | 情境 | 結果與驗收範圍 |
|---|---|---|
| P1-1 | 批次中斷 | Dashboard 和 Alert 提示唯讀比對，指定組織時使用同範圍預覽。Classic 三筆還原在第二筆斷線、逾時、強制終止，分已落地和未落地，四版共 24 例。核對備份、標題、版本和兩次 diff。強制終止沒有事後提示，其他情況另實際執行提示。 |
| P1-2 | 聯絡點並發覆寫 | 修正前 13.4.1 第一筆寫完後另一人改第二筆，CLI 仍蓋掉第二筆並寫完三筆。修正後每筆 PUT 前重讀可見狀態，四版均保留第二筆並停止，第三筆未動。Workspace 另以 fixture 驗證。最後 GET 和 PUT 間仍無鎖，遮蔽後的秘密變動無法識別。 |
| P1-3 | 混合備份補缺 | 四版混合缺少 email 聯絡點與 template。預覽與 --yes 均停止，顯示各類可補、被擋與既有數量。只提示安全子目錄，照提示預覽零寫入。 |
| P2-1 | 聯絡點差異 | 文字及 JSON 只列已知欄位，其他變動鍵計數。四版驗證 settings.addresses、巢狀 headers、自訂鍵和設定值均依規則處理。 |
| P2-2 | 機密錯誤定位 | 指出安全 UID 與保留或替換方式，特殊字元使用安全替代文字。Webhook、Slack 實測含錯誤 UID 提示和輪替，email 驗證並發與差異。測試容器內比對合成值，CLI 不解密、不發送通知。 |
| P2-3 | 備份位置 | 四版測試唯讀輸入可另存備份，Dashboard 自動目的地與 Alert 自訂目的地不可寫時均在寫入前停止，保留原錯誤並提示 --backup-dir。未自動改存。 |

重跑 [Dashboard 中斷驗收](../scripts/test-rust-live-interruption.py)、[Alert 復原驗收](../scripts/test-rust-live-alert-recovery.py) 及 [機密和 v2 衝突驗收](../scripts/test-rust-live-write-guards.py)。先建置 Rust debug CLI 並備妥四版 Docker 映像，再以 python3 分別執行。Dashboard 指紋維持選用，不新增簽核、跨 API 自動回滾或 Windows 工作。暫存紀錄位於 /tmp/codex/grafana-utils/review/20261230T015514Z-nine。

### 驗收結果與複評

- 完整 Rust 測試 2,425 通過，1 忽略。首輪複評 AGY 7.89、Claude 8.3。補上兩種 restore 的補缺預覽及四個寫入入口的中斷建議後，重建 CLI，249 個 Help 相關測試通過。另以臨時預覽檔逐條檢查 14 個範例的 CLI 參數解析，未執行範例中的寫入。文件、man、HTML 及格式檢查通過。
- 最後一輪採用八份公開短 Help 及相同的去識別實測摘要，兩位評審未親自操作。依功能／日常易用／安全分項，AGY 為 8.2／7.8／8.4，Claude 為 8.5／8.0／8.5。加權 8.11 與 8.325，平均 8.2175，未達 9。評分屬主觀判斷，不宜用分差推論程式回歸。
- 維持既定指紋與預覽策略。若再投入，優先驗證混合 Alert 規則、範本及政策樹中斷與低權限帳號。強制終止後仍需透過兩次比對核實狀態。持久進度檔或單步互動確認涉及本機留存和操作流程，尚未採用。跨組織互動或需建立組織時，請分別選定現有組織後再指定自訂備份位置。

## 2026-12-30 後續驗收

- [x] Classic 聯絡點。隔離 Grafana 12.0.0、12.4.18、13.4.1 實測 POST 會接受遮蔽值，PUT 省略或清空 Webhook 密碼會遺失原值。alert import、restore 和 Workspace 寫入前阻擋不安全操作。相同 UID、整合類型和欄位可用精確的 [REDACTED] 沿用目標值。允許明確輪替，無法由遮蔽備份復原舊值。文字 diff 遮蔽 settings 與 secureSettings。
- [x] 原生 v2。13.4.1 在 CLI 最後一次 GET 404 後注入競爭建立，CLI 的 POST 收到 409，退出 1，重跑全程 GET 並略過，退出 0。競爭者標題及 resourceVersion 未變。12.0.0、12.0.10、12.4.18 穩定 v2 集合 404 後無寫入。現有建立策略通過，未改 Dashboard 寫入行為。
- 重跑方式為先在 rust 下執行 cargo build --locked --bin grafana-util，備妥上述四個 grafana/grafana 映像，再於根目錄執行 [python3 scripts/test-rust-live-write-guards.py](../scripts/test-rust-live-write-guards.py)。四版 Webhook 密碼、Slack URL 的拒寫、保留、輪替、補缺、匯出、預覽與比對皆實測，包含第二筆拒絕時第一筆零寫入及文字與 JSON 不洩漏合成機密。僅測容器內讀回，沒有送出通知。Workspace 以 Rust fixture 驗證。未遍測其他整合，Windows 依決定排除。
- cargo test --locked -j2 --quiet --no-fail-fast 通過 2412、忽略 1。AGY 功能／易用／安全 8.2／8.0／7.8，Claude 8.8／8.4／8.7。兩者僅依去識別摘要及公開 Help。評分後補 Help、阻擋巢狀或不完整遮蔽標記，補 JSON 與整批防護實測，重驗四版及 31 項相關 Rust 測試。fmt、Clippy、文件與產物檢查通過。保留 Dashboard 選用指紋與手動回復，跨 API 中斷和預檢後同時改動仍有風險。暫存測試紀錄 /tmp/codex/grafana-utils/review/20261230T014340Z-contact。

## P1 · 補缺、比對及還原

1. [x] 混合備份補缺。Dashboard Classic、v2 和 Alert 的 restore 維持只更新。依提示執行 import --missing-only 預覽，確認後加 --yes。既有項目略過，拒絕混用覆寫。Alert 僅新增具穩定識別的 rule、contact point、mute timing。缺少 template 時拒絕整批寫入，避免 PUT 覆寫。
2. [x] Dashboard、Alert、Datasource diff 統一為 0 一致、1 差異、2 失敗。錯誤與非預期 JSON 由 CLI fixture 驗證。Access 各 diff 仍以 0 表示執行成功、1 表示錯誤。未調整 history 或 status。
3. [x] 保留可重跑的實機驗收。執行 RUST_LIVE_SCOPE=restore bash scripts/test-rust-live-grafana.sh，指定隔離容器、埠和映像。驗證 --if-match @preview.json、備份失敗零寫入、過期拒絕、補缺重跑、還原及再還原。Classic 還原會新增版本，還原後比對內容才忽略版本，既有項目仍讀回核對版本。

## P2 · 操作、成本及平台

4. [x] 短版 Help 與預覽摘要調整。日常只更新請用 restore，--update-existing-only 留在 --help-full。短版列出補缺限制、備份位置與機密提醒。
5. [x] 中英手冊補專案外 --backup-dir、before-* 保存及權限限制。寫入前印出備份回復方式，執行中斷提示已確認寫入、當前項目及尚未嘗試數。無跨 API 自動回滾。
6. [x] 13.4.1 量測 100 筆缺少的規則，預覽 GET 從 200 降至 101。僅同一目標同次預覽共用已驗證的集合，單筆查詢、權限錯誤和寫入前重查保留。21 筆 Dashboard 每頁 5 筆，共 5 頁、49 GET，未改動。
7. [x] 跨組織同 UID 異類型拒寫、401/403 fixture、互動取消、中文空白和單引號路徑已驗。原生 Windows 排除，不列入本次驗收。

## 2026-12-30 驗收與複評

- 隔離 Grafana 12.0.0、12.0.10、12.4.18、13.4.1 通過上述還原腳本。12.4.18、13.4.1 另交換檔名順序重跑。12.0.0 的 Classic 與 Alert rule 搬移至 12.4.18、13.4.1，另驗 13.4.1 混合目錄與 v2。12.0.10 僅驗腳本。三版重送 Alert 新增請求回 409 或 400，讀回未變。
- cargo test --locked -j2 --no-fail-fast --quiet 通過 2409、忽略 1。fmt、Clippy -D warnings、214 頁文件及 AI 工作流程、man/html 檢查通過。複評後修改 Help 並加 Windows 專用測試，重建 CLI、重驗 250 項 Help 和備份測試及文件。診斷紀錄暫存於 /tmp/codex/grafana-utils/review/20261229T104848Z-all。
- AGY 功能／易用／安全 8.5／8.0／8.5，Claude 9.0／8.3／8.8。均依去識別摘要和 Help，未執行程式。已補短版備份位置、補缺範圍與機密提醒。含 redacted 或 importable 標記的 inventory 拒絕匯入。Classic 的聯絡點機密不保證可復原，未驗不同插件對遮蔽值的行為。未在實機製造 v2 最後一次 GET 與 POST 之間的並發衝突。

## 已有成果與暫緩項目

- A3、M4、R1 的 Classic／v2、空備份、跨版本、權限、覆寫前備份、漂移及中斷已有分項證據。保留未涵蓋的資源差異，不重啟整套審查。七月原始清單與八月待驗註記應搭配後續紀錄閱讀。根目錄 [TUI 待辦](../todo.md) 的舊版基線不代表目前優先順序。
- 保留預設預覽、--yes、Dashboard 選用指紋、Alert 覆寫必要指紋、自動備份、受管資源拒寫。Datasource 即使可見欄位相同仍可能要輪替機密，不自動略過明示覆寫。還原不等於刪除新資源或跨 API 交易回滾。
- A1、T2 限實際差異或重複錯誤再處理。暫緩大規模重構、原生 v1 寫入、Git Sync、集中通知管理、多人簽核與全域自動回滾。[Grafana 14 告警合約與實測](2026-12-26-upstream-review.md)獨立追蹤，尚無正式版驗收紀錄。

## 依據與交付檢查

- [Alert 補回與比對](../rust/src/commands/alert/import_diff.rs)、[Classic 既有 UID](../rust/src/commands/dashboard/import/apply_live.rs)、[原生 v2](../rust/src/commands/dashboard/import/resource_v2.rs)、[CLI 退出碼](../rust/src/bin/grafana-util.rs)、[Datasource 比對](../rust/src/commands/datasource/runtime_sync.rs)。
- [CI 版本](../.github/workflows/ci.yml)、[實機腳本](../scripts/test-rust-live-grafana.sh)、[CLI 整合測試](../rust/tests)。正式提交前另檢查尚未追蹤的 Rust 模組、文件及產物是否完整納入，再做整合驗證。
