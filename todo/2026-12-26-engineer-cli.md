# 工程師日常操作簡化 S1–S7

## 2026-12-29 · 目錄自動辨識與補回提示

- [x] dashboard diff 預設與 import 共用格式辨識。混合備份可能由 raw 改選 v2，仍可明示 --input-format raw。模擬測試確認只有集合 404 可改用獨立 Classic 副本，401／403／500 均停止。
- [x] Dashboard 與 Alert 還原略過缺少資源時，在 stderr 提供 import 預覽，不自動補回。提示省略 URL 和憑證，保留目標範圍。Dashboard import --update-existing-only 同樣適用。

隔離 Grafana 12.0.0、12.4.18、13.4.1 實測 Classic 與 Alert rule 預覽、寫入、過期拒絕、自動備份及復原。刪除測試資源後，實際執行預覽與寫入兩種情況印出的補回預覽，確認不改目標。13.4.1 另驗 v2、混合備份、指定 raw、跨組織補回提示及組織 ID。362 項 Rust 針對測試、5 項 CLI 整合測試、build、fmt、Clippy、雙語文件契約和產物檢查通過。短效紀錄在 /tmp/codex/grafana-utils/review/20261229T101451Z-detect/。

依 8 份公開 Help 與去識別驗收摘要複評，功能／易用／安全分別為 AGY 8.5／8／8.5、Claude 9／8.6／9.2。按 40%／35%／25% 加權平均 8.62。後續可評估將 --update-existing-only 移至完整說明，以及在 alert diff 短版標明退出碼。維持 Dashboard 指紋選用。

## 2026-12-29 · 統一輸出參數與範例順序

- [x] Dashboard、Alert 的 diff、import、restore 都能用 --json 或 --output-format json，兩種寫法互斥，預覽格式不能與 --yes 混用。匯出仍用 --output-dir。修正 Dashboard diff 新捷徑初版誤用布林旗標預設值，未指定格式時仍輸出文字。
- [x] 8 個日常指令的短版範例緊接 Usage。匯入和還原先預覽、再核對、最後寫入。Dashboard 指紋選用、Alert 覆寫必填，保留自動備份。

233 項 Rust 測試、build、fmt、Clippy、文件契約與 man／HTML 產物檢查通過。實際 CLI 核對 8 組短版及完整版。隔離 Grafana 12.0.0、12.4.18、13.4.1 的 Classic Dashboard 與 Alert rule 兩種寫法輸出相同，有差異時退出碼均為 1。另驗參數衝突、過期拒絕、備份與復原。13.4.1 原生 v2 目錄第一次按預設 raw 拒絕，補 --input-format resource-v2 後單獨重測通過。短效紀錄在 /tmp/codex/grafana-utils/review/20261229T085815Z-output/。

複評依公開 Help 與驗收摘要。功能／易用／安全分別為 AGY 8.5／8／8.8、Claude 9／8.5／9。按 40%／35%／25% 加權平均 8.61，易用性維持 8.25。兩者都建議 diff 目錄自動辨識。混合備份可能切換比對來源，這輪保留 raw 預設。後續可優先評估僅有 v2 的目錄，以及 restore 略過缺少項目時如何提示 import。

## 2026-12-29 · 日常 Help 與覆寫提示

- [x] Dashboard、Alert 的 export、diff、import、restore 短版 Help 共 453 → 282 行。進階參數移至 --help-full，補上 alert export 完整說明。同步雙語 README、契約及測試。
- [x] Dashboard 指紋維持選用，Alert 覆寫仍須提供指紋。預設預覽，--yes 才寫入。省略 Dashboard 指紋時，自動備份可供復原，但無法阻止覆蓋預覽後的新變更。

實際 CLI 核對 8 個短版與完整版。229 項 Rust 針對測試、build、fmt、Clippy、文件契約與 AI workflow 通過。隔離 Grafana 12.0.0、12.4.18、13.4.1 均完成 Classic 匯入與還原，省略指紋會提醒一次並建立備份，過期指紋遭拒。Alert rule 缺指紋覆寫及還原遭拒，核對後可完成。13.4.1 另驗 v2。最後僅調整 Help 排版與重複提示，重驗 CLI。短效紀錄在 /tmp/codex/grafana-utils/review/20261229T063518Z-help/。

依 8 份短版 Help 與去識別驗收摘要複評，功能／易用／安全依序為 AGY 8.5／8／8.5、Claude 9／8.5／9。按 40%／35%／25% 加權，兩者平均 8.58。後續可統一輸出選項與範例順序。保留明確預覽與只更新既有項目的參數，備份自訂位置留在完整版。單組織 Dashboard 有待寫入變更時已有帶指紋的寫入指令。

## 2026-12-29 · 簡化還原與備份

- [x] alert restore 預覽並只復原現有項目，寫入使用 --yes 和已核對的指紋。還原與匯入指紋不可混用。
- [x] Dashboard 與 Alert 匯入及還原支援 --if-match @preview.json，保留直接指定 SHA-256。拒絕無效或已過期的預覽。
- [x] 覆寫時自動建立不覆蓋舊檔的私有 before-* 備份，保留 --backup-dir 自訂位置。預覽不建立備份，失敗時停止寫入。備份後顯示 restore 預覽指令。已同步中英文文件和產物。

隔離 Grafana 12.0.0、12.4.18、13.4.1 實測 Classic Dashboard 和 Alert rule 搬移、過期拒絕、備份權限、還原、缺少規則略過、Dashboard 重跑不多建備份、跨組織檢查。13.4.1 另測 v2。Rust 全套 2,392 通過、1 忽略，文件契約與產物通過。複評後簡化備份完成提示，再跑 5 項針對測試、build、fmt、Clippy 和三版實機 CLI，包括執行輸出的 restore 預覽。短效紀錄在 /tmp/codex/grafana-utils/review/20261229T062520Z-auto/。

依 CLI Help 與驗收摘要複評，功能／日常易用／安全依序為 AGY 8／7.5／8.5、Claude 8.8／8.4／9，加權平均 8.33。共同建議精簡短版 help，並評估 Dashboard 非互動覆寫強制指紋。後者會改變日常寫入方式，這輪維持選用。

## 2026-12-29 · 原生選取與跨組織保護

- [x] 原生 v2 勾選子集，僅備份及寫入已選項，取消不寫入。選取範圍須涵蓋每組資料來源映射。
- [x] 跨組織 Classic import／restore 預覽提供整批 ifMatch。限非互動、既有目的組織，不可同時建組織。寫入前檢查全部目標，再逐組核對。開始寫入後若中斷，先前已完成的更新仍會保留。
- [x] 更新 help、中英覆寫與 Alert 回復範例。沿用 Unix 私有備份權限，新增逐檔讀回比對，涵蓋索引。
- [x] 三個隔離版本均驗證兩個組織匯入及還原。第二組織變更時，舊指紋阻止整批寫入及備份發布。重新預覽後可備份及回復。12.0.0 匯出 Classic 在 12.0.0、12.4.18、13.4.1 驗證選取、取消、映射與回復。13.4.1 另以 PTY 驗證 v2 二選一，只有一份備份，未選取面板不變。兩個 12.x Lab 無穩定 v2 匯出。

Rust 全套 2,383 通過、1 忽略。整理非 TUI 建置的變數宣告後，針對性測試 41 通過。build、fmt、Clippy、文件產物及契約檢查通過。無預設功能 check 成功並有 16 個未使用程式碼警告。暫存紀錄在 /tmp/codex/grafana-utils/review/20261229T061653Z-subset/。

依 Help 節錄與驗收摘要複評，功能／易用／安全依序為 AGY 8／7.5／8.5、Claude 9／7.5／8.6。按 40%／35%／25% 加權平均 8.16。兩者建議評估 alert restore 與減少手動輸入指紋、備份路徑。單組織預覽已有可核對的寫入建議。自動建立備份涉及儲存位置與保留策略，這輪維持明確指定路徑。

## 2026-12-29 · Dashboard 覆寫與互動搬移

- [x] 單一組織非互動更新的 import／restore 預覽 JSON 加入 ifMatch，與 stderr 一致。無可用指紋時不輸出該欄位。
- [x] 實際覆寫前只提醒缺少的指紋或備份，不增加確認步驟，略過預覽、新增與未變更項目。跨組織和互動時不提示無法使用的 --if-match。
- [x] 互動選取允許 --map-datasource。Classic 核對所選映射內容與已檢視資料，v2 維持整批確認。取消無寫入，映射限單一組織。

### 實機與回歸

以 12.0.0 Classic 匯出檔在隔離 Grafana 12.0.0、12.4.18、13.4.1 跑實際 CLI。用 PTY 操作預覽、取消及選取一張寫入，讀回確認資料來源 UID、查詢文字、另一張面板及原檔。首次測試發現標題框裁掉映射提示，已調整並驗證可見。三版皆核對 JSON 指紋、過期拒絕、無變更不警告及缺少一項或兩項保護的提醒。13.4.1 另測原生 v2 互動映射、指紋和還原，兩個 12.x Lab 未提供穩定 v2 匯出。

完整 Rust 測試 2,377 通過、1 忽略。build、fmt、預設 Clippy -D warnings、文件和產物檢查通過。無預設功能的 cargo check 成功，有未使用的 TUI 程式碼等警告。Lab 及測試資料已移除，短效紀錄在 /tmp/codex/grafana-utils/review/20261229T022950Z-dashboard/。

### 本輪複評

依去識別化 help 和實測摘要，依序為功能、易用、安全。AGY 8.0／8.0／8.5，Claude 9.0／8.3／9.0。按 40%／35%／25% 計算，兩者平均 8.44。易用性平均從 7.50 升至 8.15。建議後續評估 v2 子集選取、多組織指紋與短版覆寫範例。對備份權限的意見來自說明文字，尚未確定是程式缺陷。

## 2026-12-29 · 匯入與還原一致性

Rust CLI 匯入與還原預設只預覽，寫入需 --yes。允許開發中變更，保留 Grafana 12／13。既有自動化和範例同步調整。

- [x] P0 Alert 覆寫前建立私有索引備份並讀回驗證。用 --if-match 比對預覽的輸入、URL、組織與可見目標內容。
- [x] P0 憑證說明優先引導 prompt 及環境變數。Basic auth 環境變數須成對設定。
- [x] P1 說明 Alert 可還原匯出、完整原生物件和遮蔽快照差異。
- [x] P1 dashboard restore、alert import/diff 精簡與完整 help。
- [x] P1 範例使用位置參數、profile、預覽再 --yes。保留各命令專用的輸入方式。workspace import-resource 用 --yes 取代 --apply。
- [x] P2 還原提供 text、table、json，--json 為捷徑。Alert 預覽 JSON 的 ifMatch 與 stderr 建議分開輸出。

### 驗收與限制

真實隔離 Grafana 12.0.0 → 12.4.18 → 13.4.1，用 grafana-util 匯出及跨版搬移 Classic Dashboard、Alert rule、Datasource、Team。三版均確認預覽無變更、Dashboard 與 Alert 拒絕舊指紋、備份及回復、面板歷史還原、告警備份失敗阻止寫入、通知包重匯與 diff。User、Org、Service account 僅驗證匯出與預覽。原生 Variable 在 13.4.1 驗證預覽、建立、再預覽 unchanged。未測 Grafana 14、Python 或真實客戶環境。

實機修正兩例。Team 建立後先查成員，避免重複加入建立者。12.0 內建聯絡點 UID 為空時只略過唯一且可見內容相同的項目，歧義或不一致即停止。備份無法復原 Grafana 遮蔽的秘密，檢查與寫入間仍可能有並行編輯。Dashboard 保留選用指紋和備份。

驗證通過 cargo test --locked -j2 --no-fail-fast --quiet（2,372 通過，1 忽略）、fmt、build、Clippy -D warnings、quality-docs-surface、quality-ai-workflow、man-check、html-check。後續補充 Alert PATH 說明並重跑聚焦 help 測試。短效紀錄位於 /tmp/codex/grafana-utils/review/20261229T020633Z-preview/，容器與合成資料已移除。

### 複評

AGY 和 Claude 依去識別化 help 與實測摘要獨立評分，功能、易用、安全的權重為 40／35／25。AGY 8.5／7.5／9.0，加權 8.28。Claude 8.5／7.5／8.5，加權 8.15。AGY 起初將指紋誤認成憑證，釐清後撤回，另用 loopback fixture 確認 stderr 的指紋與 JSON ifMatch 一致且兩個輸出均無隨機 Bearer 憑證。只有 Alert 的 --replace-existing 寫入強制要求指紋及備份目錄。

此輪複評提出的三項 Dashboard 改善已於上方「Dashboard 覆寫與互動搬移」完成。

## 2026-12-28 · 提交前審查與 P2

開發中調整 dashboard diff 退出碼，一致 0、差異或缺面板 1、失敗 2。Classic 互動選取發生在 UID 對應之前，保留互斥限制，改在讀取憑證前提示使用非互動預覽。審查另重現忽略組織標頭時可能寫錯組織，已於指定組織及分流存取前核對 /api/org。僅列組織計畫的表格不讀取面板。

實測隔離 Grafana 12.0.0、12.4.18、13.4.1。cross.py 129 次 CLI 涵蓋三種退出碼、錯誤認證、互斥指引、六向搬移與還原，45 份來源雜湊不變。lab.py 71 次 CLI 涵蓋三版同 UID 跨組織隔離、復原預覽、空清單、混合格式與 13.4.1 原生 v2 還原。忽略組織標頭以 loopback fixture 重現，未測外部資料來源。容器已移除，短期證據在 `/tmp/codex/grafana-utils/review/20261228T092918Z-p2/`。make quality-rust 2353 passed、1 ignored，fmt、Clippy、文件與輸出契約檢查通過。

## 2026-12-28 · 日常驗收 P0／P1 修正

已完成下方三項修正。復原預覽保留明確指定的 profile，不印網址或憑證，仍須沿用原設定與連線覆寫。空資料夾清單、缺檔與解析錯誤分別回報。混合備份提示實際格式及如何讓兩邊一致，保留目錄 diff 預設 raw、import 預設 auto、原退出碼、JSON 與寫入防護。

隔離 Grafana 12.0.0、12.4.18、13.4.1 實測通過。65 次 CLI 操作涵蓋三版 Classic、13.4.1 原生 v2 復原及多組織預覽、混合格式和資料夾錯誤。另 99 次操作覆蓋六個方向的 Classic 搬移與還原，45 份來源檔案雜湊不變。使用合成面板，未驗證遠端查詢結果。短期紀錄在 `/tmp/codex/grafana-utils/review/20261228T092024Z-fixes/` 的 accept-0meksbkb 與 accept-feis4cpj，容器已移除。

`make quality-rust` 通過，2347 passed、1 ignored，含 fmt 與 Clippy。已執行 `make man html quality-docs-surface quality-ai-workflow man-check html-check quality-output-contracts` 和 `git diff --check`。P2 留待後續。

## 2026-12-28 · 日常操作一致性驗收

完成三路獨立檢查及真實 Grafana 操作驗收。基於 dev bc06b9f7 加既有未提交修改，未改 Rust、預設、選項或輸出契約。只修正雙語 recipes 與生成的手冊，記錄後續建議。未使用既有 Grafana 服務。

### 工程師實際操作

每個環境先建立一次 profile，本輪使用 `config profile add` 和 `--password-env`。下表以一次 CLI 呼叫為一步。已設定 profile 後，驗證命令另計。

| 情境 | 建議步數 | 可省略與保留 |
| --- | --- | --- |
| 備份 | 1 | 已核對預設 profile 且目錄為全新時可直接 `dashboard export`。預設寫入 dashboards。重跑會拒絕覆寫。定期備份指定新的 --output-dir。 |
| 跨環境首次搬移 | 3，已有備份則 2 | 匯出、目的端 `import PATH --dry-run`、移除 --dry-run 寫入。保留目的端 --profile。無須另外執行 plan 或 workspace。需要確認內容時另跑 diff。 |
| 搬移後更新 | 2 | 預覽時加 --replace-existing、--backup-dir，核對後執行含 --if-match 的建議指令。UID 不同才加 --map-datasource，保留來源資料夾才加 --ensure-folders。 |
| 復原覆寫 | 2 | `restore PATH --profile stage` 預覽後沿用該 profile，加 --yes 和 --if-match。省掉 --update-existing-only、--dry-run。缺少的 UID 會跳過，須由原始備份另作 import 預覽。 |
| 線上歷史版本 | 2 | history restore 以 --version、--dry-run 預覽，核對 currentVersion 後用 --if-current-version 和 --yes 建立新版本。 |

### 跨版本實測

三組版本兩兩雙向皆通過，合計六個方向。每個方向均核對 Classic 資料夾、面板 UID、查詢、資料來源對應、拒絕重複建立、受指紋保護的覆寫與復原、重跑後版本不變。新舊還原預覽的 JSON 與指紋一致。45 份來源檔案雜湊未變。另驗證 General 的短路徑、缺少 UID 時只跳過、線上歷史還原，以及單檔或目錄輸入。

| 來源 → 目的 | 含資料夾和 UID 對應的命令編號 | 短路徑命令編號 |
| --- | --- | --- |
| 12.0.0 → 12.4.18 | 22–34 | 27–36 目錄 |
| 12.0.0 → 13.4.1 | 35–47 | 37–46 目錄 |
| 12.4.18 → 12.0.0 | 48–60 | 47–56 單檔 |
| 12.4.18 → 13.4.1 | 61–73 | 57–66 目錄 |
| 13.4.1 → 12.0.0 | 74–86 | 67–76 單檔 |
| 13.4.1 → 12.4.18 | 87–99 | 77–86 單檔 |

### 驗收發現

- [x] P0 復原預覽指令漏帶原有 profile。以 12.0.0 為預設，分別覆寫 12.4.18 和 13.4.1 後，照貼指令會查錯站台，exit 0 但跳過面板。加回 --profile 即得到正確的更新預覽。見 edge 018–020、028–030，`import/backup.rs` 的 recovery_preview。未執行錯站寫入。建議保留 profile、組織及 namespace，不能安全重建連線時明示須指定目標。不要在指令中輸出憑證。
- [x] P1 General 的 folders.json 確實存在且為空陣列，三版使用 --ensure-folders 均誤報找不到檔案。見 edge 003、013、023。建議只區分空清單與檔案缺失的錯誤文字，先保留退出碼和寫入限制。
- [x] P1 混合備份在 13.4.1 的目錄 diff 預設 raw，import 預設 v2。--ensure-folders 會讓 auto 選 Classic。需要保留 Classic 資料夾時兩邊明確選 raw。兩個 12 版本的 auto 比對已確認會在集合 404 且有 Classic 副本時回退。避免直接更換既有腳本預設。
- [x] P2 已區分 diff 報告與執行錯誤，並在 --interactive 和 --map-datasource 衝突時提示移除 --interactive、保留 UID 對應並加上 --dry-run。
- [x] 原雙語搬移範例直接向目的端匯入 prompt/。三版實測均拒絕，改用 Classic 匯出根目錄、明確 profile 與預覽，並補上復原目標提醒。

### 證據與限制

`cargo build -j2 --locked --bin grafana-util` 後使用實際入口，實測 Grafana Docker 和合成面板，未實測遠端資料來源查詢結果。暫存目錄 `/tmp/codex/grafana-utils/review/20261228T090405Z-accept/`，依序為 accept.py、short.py、edge.py，對應 accept-uweq5_uk、accept-fkw4ztgc、accept-wip9rdb4。99 + 86 + 30 共 215 次命令，含負向與差異案例，173 次 exit 0、39 次 exit 1、3 次 exit 2。容器已移除。make man html quality-docs-surface quality-ai-workflow man-check html-check quality-output-contracts 及 git diff --check 通過。本輪未重跑完整 Rust 測試。

## 2026-12-28 · 比對與還原 W1–W4

沿用 V1–V3。保留舊命令、預設及 stdout 契約。以三版 Grafana 隔離驗收、Rust 與文件檢查及同標準外部重評收尾。

- [x] W1 diff 與 import 於 stderr 顯示 selected=，說明混合格式選擇與 404 回退。保留目錄的 raw／auto 預設，兩者可明確選 auto。
- [x] W2 dashboard restore PATH 預設預覽，--yes 才更新既有面板。沿用 update-existing-only 及指紋、備份、多組織防護。指定 namespace 強制 v2。保留 r、re 原有 review 縮寫。補雙語指令頁、man 與 HTML。
- [x] W3 Classic 新建預覽若會落到 General，且有可驗證的來源資料夾索引與清單，於 stderr 和既有 reason 欄提示 --ensure-folders。僅作離線判斷，不新增 API 權限需求。
- [x] W4 history restore 精簡說明列出 profile 預覽、版本保護和互動範例，--help-full 保留完整選項。

最終隔離實測 13.4.1、12.0.0、12.4.18 共 92 次 CLI 操作。三版驗證 Classic、混合備份格式、還原前預覽、漂移拒絕、重跑、備份復原、多組織同 UID 隔離、缺少目標不建立、資料夾提示與建立、歷史版本預覽及還原。13.4.1 另驗 v2 還原，兩版 12 指定 v2 namespace 時拒絕寫入。測試容器已移除。暫存記錄 `/tmp/codex/grafana-utils/review/20261228T070351Z-w/` 下的 live、accept-up851kh4、quality-final、docs2、ratings。

locked build、make quality-rust（2,343 通過、1 忽略，含 fmt、Clippy）、雙語文件、man/html 生成與檢查、AI 工作流程、輸出契約及 diff 檢查通過。

AGY 與 Claude 使用相同去識別化 README 及 17 組 CLI 說明重評，未操作 Lab。功能／易用為 AGY 83／72（前次 86／74）、Claude 87／81（前次 89／82）。兩者肯定預覽保護，仍希望目錄比對預設 auto。評分未改善。為保留相容性，本輪不更換既有格式與憑證預設或改動 import 的寫入條件。後續可優先檢查缺少面板時如何引導使用 import。

## 2026-12-28 · 日常比對與安全覆寫 V1–V3

沿用 U1–U5 的工作樹與腳本契約。三版隔離 Grafana 實測、Rust 與文件檢查後交 AGY、Claude 同標準重評。

- [x] V1 diff 單檔自動辨識，目錄沿用 raw，明確選 auto 時與 import 共用格式選擇和 v2 資料來源對應。實測發現改名後的混合備份遺失 classic 路徑，已按 variants 記錄還原相對路徑，遇歧義仍拒絕。
- [x] V2 單組織非互動覆寫預覽有待寫入項目且無阻擋時，在 stderr 建議含指紋和備份路徑的 POSIX shell 指令。沿用原始輸入與選項，網址和憑證改由相同 profile 或環境提供。保留原指紋行與 JSON 契約。
- [x] V3 新增或替換 profile 實際存入明文憑證後，只在 stderr 提醒替代方案。腳本預設、stdout 不變。合成憑證 CLI 測試涵蓋明文、環境變數、加密檔與新增失敗。

最終 Lab 用真實 Grafana 12.0.0、12.4.18、13.4.1 執行 32 次匯出比對相關命令和 28 次覆寫還原相關命令。三版均驗證 Classic、改名混合備份、目標變動拒絕、重跑拒絕與還原。13.4.1 另驗 v2 單檔與目錄對應及覆寫還原。兩版 12 的 auto 混合備份可退回 Classic，僅含 v2 時拒絕。容器已移除。暫存證據 `/tmp/codex/grafana-utils/review/20261228T064918Z-v/` 下的 moved-live、replay-final 和 quality-final。

沙箱內三項 HTTP fixture 無法監聽 loopback，允許本機監聽後 `make quality-rust` 通過 2,340 項、忽略 1 項，fmt 和 Clippy 通過。另已通過 locked build、雙語文件、man/html 生成與檢查、AI 工作流程和輸出契約檢查。

重評採同一份去識別化 README 與 15 組 CLI 說明，評審未操作 Lab。功能／易用分別為 AGY 86／74（前次 82／71）、Claude 89／82（前次 87／81）。兩者都建議統一目錄預設。為相容既有腳本，仍以明確的 `diff --input-format auto` 對齊 import。未變更非互動憑證預設或強制既有覆寫指令建立備份。後續可優先簡化還原入口及缺少資料夾時的提示。

## 2026-12-28 · 匯入與復原 U1–U5

接續未提交的 P0–P2。保留原命令、別名、非互動腳本與 JSON 契約。以實際 CLI、隔離 Grafana 12.0.0、12.4.18、13.4.1、Rust 與文件驗收，再請 AGY、Claude 依同一標準評分。

- [x] U1 互動預覽、確認、覆寫前備份及寫入。Classic 限已檢視及選取項目。取消不寫入，目標變動停止。單次互動無須複製指紋。
- [x] U2 單面板往返。沿用 import PATH，隔離 Classic 與原生 v2 檔案，不掃描相鄰檔。拒絕未解析的外部輸入。
- [x] U3 原生 v2 唯讀差異。明確指定 resource-v2，先驗證集合再按名稱讀取，區分相同、缺少、變更、API 不支援與錯誤。維持 Classic 預設，v2 diff 不做資料來源對應。
- [x] U4 既有組織的 Classic 路由匯入先驗證組織與版本，分開保存相同 UID，完整發布後才寫入。還原用 before/orgs 和 --use-export-org。拒絕同時建立組織或互動選取。逐組核對指紋，寫入開始後可能部分完成。原生 v2 沿用單一 namespace。
- [x] U5 新增 profile 時雙端為 TTY 且提示輸入憑證，先選儲存模式，預選 encrypted-file。明確指定、既有 profile 替換、非互動腳本保留原行為。合成 PTY 確認設定檔不含明文，未實測 OS 金鑰圈。

隔離 Lab 在 13.4.1 → 12.0.0 → 12.4.18 → 13.4.1 逐站驗證 Classic 匯入、同 UID 跨組織隔離、空組織、末組磁碟寫入失敗、還原與重跑。三版均用 PTY 取消與確認，兩個 12 拒絕無穩定 API 的 v2，13.4.1 另驗原生比對、互動更新及重建。59 次 CLI 加 7 次 PTY，132 份來源雜湊不變。權限、異常 JSON 與版本漂移由回歸測試涵蓋。暫存證據 `/tmp/codex/grafana-utils/review/20261228T063203Z-u/`。容器均已移除。

驗收通過 `make quality-rust`（2,334 通過、1 忽略、fmt、Clippy）、CLI build、雙語文件、man/html 生成與檢查、輸出契約及 diff 檢查。

AGY 和 Claude 依相同規則、去識別化 README 節錄和 CLI 說明重評，未操作 Lab。功能／易用從 P0–P2 最終的 AGY 81／70、Claude 83／75 提升至 AGY 82／71、Claude 87／81，未達 90／88。優先評估讓 diff 支援單檔、自動辨識格式及 v2 資料來源對應，並讓腳本更容易沿用預覽指紋。保留舊腳本的憑證儲存行為。覆寫備份僅還原已存在面板，不自動刪除新增面板或復原資料夾、權限。

## 2026-12-28 · 工程師操作驗收 P0–P2

基線 dev bc06b9f7，Claude 功能 87／易用 73，AGY 83／71。保留原有命令、別名、寫入條件、預設與機器輸出。限隔離測試。

- [x] P0 修正歷史還原確認條件和 provider 範例。profile 說明明文風險及替代方式，實測 token-env 只記錄變數名稱。
- [x] P1 export、import、diff 分成常用說明與完整參考，優先使用 profile、短路徑及預覽。備份完成後在 stderr 印復原預覽，失敗時指引檢查殘留及另選新目錄。
- [x] P2 盤點命令與確認參數，完成跨組織備份評估。保留以下相容性及安全限制。
- [x] `make quality-rust` 通過 2322 項、忽略 1 項，fmt、Clippy、build、雙語文件、man/html、輸出合約與 diff 檢查通過。隔離 Grafana 12.0.0、12.4.18、13.4.1 共 82 次 CLI 操作，63 份來源檔雜湊未變。驗證 Classic 跨版備份與回復、根目錄和 raw/ 比對一致、復原預覽及寫入失敗，13.4.1 另驗原生 v2。已移除容器。暫存證據 `/tmp/codex/grafana-utils/review/20261228T060622Z-px/`。

### P2 當時結論（多組織限制已由 U4 更新）

- 主範例用 `dashboard export`，`export dashboard` 仍共用同一實作。Alert 的 `add-rule` 用於建立受管理規則，`new-rule` 產生低階範本。保留兩者。保留既有輸出捷徑及 `--output-format`。
- `--replace-existing` 允許更新，`--if-match` 是選用的版本與輸入比對。`history restore --yes` 確認還原，`--prompt` 可互動確認。Workspace 的 `apply --live` 執行已儲存計畫，`import-resource --apply` 寫入單一資源，`alert apply --approve` 核准告警計畫。維持各自的寫入條件，日常操作不新增核准步驟。
- `import/routed.rs` 逐組匯入，解析目的組織時還可能建立組織。維持拒絕 `--use-export-org --backup-dir`，改提示逐組明確指定目標及獨立新目錄。若擴充，須先以唯讀方式解析全部目的地，按組織隔離同 UID，在所有備份成功發布後才可開始寫入。驗收須含末組讀取或磁碟失敗零寫入、空組織、版本漂移、兩種格式回復及部分失敗。

### 重評與後續

兩次均提供相同評分規則、去識別化 README 節錄和實際 help，含新增完整參考。分數依序為功能／易用。首輪 Claude 86／76、AGY 81／68。實測三版均可直接比對單組織 Classic 備份根目錄後，統一路徑、補還原限制及 history 入口。最終 Claude 83／75、AGY 81／70。分數屬主觀文件評估，未達原訂 90／88。

- [x] 憑證預設與既有腳本相容策略見 U5。互動預覽與備份整合、單一面板分享檔匯入及原生 v2 diff 見 U1–U3。

## 2026-12-26

沿用 [資源路線](2026-12-26-resource-roadmap.md) 的寫入保護和既有 dev 工作。限本機合成資料，不碰現有 Grafana，不提交或發布。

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
