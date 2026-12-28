# Grafana 資源擴充與架構改善

## 96778167 後續 · 面板備份與還原

- [x] 整合審查匯出、空備份、覆寫和歷史還原。重現並修正兩個漏檢情境：原生 v2 零筆目錄在 objects/ 旁殘留面板檔，以及多組織匯出的有效組織目錄指向符號連結。兩個回歸測試先失敗後通過。三版隔離 Grafana 實際 CLI 150 次，265 份來源檔雜湊不變。Rust 2318 通過、1 忽略，fmt、Clippy 和文件檢查通過。分組提交後以 dev 的 GitHub Actions 記錄追蹤遠端驗收。

- [x] A3／M4／R1e 多組織全空、部分空與原生資源零筆匯出。補齊空組織索引及摘要，核對組織與檔案數，修正相對路徑重複串接。空組織跳過寫入，指定建立缺少的組織也不會新增。舊式無索引組織以實際檔案數合併，避免誤報零筆。
- [x] 隔離 OSS 13.4.1 → 12.0.0 → 12.4.18 → 13.4.1，實際 CLI 150 次，265 份備份檔雜湊不變。驗證兩組織全空、部分空、預覽和重跑、保留目標原面板及缺少的空組織。另放回真實面板檔確認零筆資料夾會拒絕還原。三版均測 Classic 和混合匯出。兩版 12 的穩定 v1／v2 均回 404，僅原生格式時拒絕，混合備份可用 Classic。13.4.1 另驗 v1 封存、v2 空備份及明確指定格式。零個可見組織與錯誤回應另用 Rust fixture 驗證。腳本、輸出與測試紀錄在 `/tmp/codex/grafana-utils/dashboard/20261228T035622Z-orgempty/`，系統可能清理。

- [x] A3／M4／R1d 單組織 Classic 空備份可用根目錄及 raw 比對、預覽、匯入與重跑。匯出零筆時拒絕殘留面板。選用 `--backup-dir` 時先保存既有目標，拒絕重用舊目錄，預覽不落盤。覆寫前檢查已知受管面板，v2 讀回備份確認可辨識。
- [x] 隔離 OSS 13.4.1 → 12.0.0 → 12.4.18 → 13.4.1，實際 CLI 69 次，63 份來源檔雜湊不變。空備份套到非空目標不改資料。三站均驗證 Classic 覆寫、還原、重跑、過期指紋拒絕及 Unix 權限。13.4.1 另核對原生 v2 還原前後的完整 spec、名稱與資料夾。經 v2 寫入後 Classic 讀回可能補入預設值或調整 schemaVersion。
- [x] 限制 CLI 子程序單檔大小，三站在備份第二張面板中途及匯出覆寫時收到 EFBIG。前者整批未寫入 Grafana，後者保留舊檔。未模擬整個磁碟耗盡或斷電。

- [x] A3／R1c 預覽後變更及中斷回復。單組織非互動覆寫可使用 `--if-match`，預覽指紋由 stderr 提供。Classic 綁定目標組織、面板及指定的資料夾路徑檢查，固定這次套用的輸入。歷史還原可指定 `--if-current-version`，拒絕空歷史資料和明確矛盾的版本。保留不帶旗標的用法。
- [x] 隔離 OSS 13.4.1 → 12.0.0 → 12.4.18 → 13.4.1。最終驗收實際 CLI 92 次，63 份備份檔雜湊不變。各站在預覽後改動最後一張、改本機檔案、切到另一組織或變更資料夾路徑，舊指紋均遭拒絕。13.4.1 另驗原生 v2 過期拒絕與更新。
- [x] 本機轉送器在第二筆 POST 前另寫入同一 UID，真實 Grafana 12.0.0／12.4.18 回 412，13.4.1 回 409。第一筆成功、第二筆保留他人修改、第三筆未動。預覽還原第一筆後再編輯，拒絕舊版本 2，核對版本 3 後把版本 1 還原為 4，重送舊條件遭拒。跨版整批重新預覽、套用及重跑未多寫版本。另在第二筆成功後攔下 HTTP 200。三版均只送出一次該筆 POST，舊指紋無法重試，讀回後逐筆還原兩張，第三張版本及內容未變。未測斷電，不自動回滾。暫存腳本與紀錄在 `/tmp/codex/grafana-utils/dashboard/20261228T022229Z-drift/`，可由系統清除。

- [x] A3／M4 合併索引完整性。自動選路及指定 v2 不再跳過部分缺少路徑的面板，拒絕重複路徑、錯置 UID、錯誤資源類型及缺檔。沿用先前 13.4.1 備份副本，實際 CLI 預覽及匯入共 20 組異常案例均退出 1、零請求。完整備份另 4 組各一次 GET 後收到本機模擬 403，未寫入。保留單獨目錄用法，無 UID 的舊索引無法核對身分。

- [x] 匯出核對回應 UID，避開清單檔名。Classic 預先檢查檔案與歷史目錄衝突，原生資源逐筆檢查。歷史版本逐檔替換，該面板寫完才清理過期版本。測試覆寫失敗保留舊檔及不刪 vendor.history.json。
- [x] Classic、auto、v2 共用檔案辨識。舊備份中的 raw/history/index.json 可供比對及預覽。拒絕錯誤的資料夾欄位、重複的索引 UID、格式錯誤的 v2 labels／annotations、歷史還原目標資料夾格式錯誤。同步中英文命令手冊。
- [x] 隔離 Grafana 13.4.1 → 12.0.0 → 12.4.18 → 13.4.1，實際 CLI 50 次。各版六張面板，含平鋪、分層、歷史覆寫、預覽、匯入、diff、讀回、還原和 cpu__main／cpu_main 同路徑拒絕，244 個備份檔雜湊未變。13.4.1 另跑原生 v2 匯出及預覽。另以本機 HTTP fixture 驗證三種 Classic 錯誤的預覽與匯入均回傳 1、零 POST。

R1 其他資源另行評估。逐檔替換無法保證整批一致，仍建議每次完整備份使用新目錄。舊版自動選路計畫見 [七月待辦](todo.md)，以 A1／A3 的實際覆蓋為準。互動模式的測試缺口見 [根目錄待辦](../todo.md)。

## 2026-12-28 · P1–P3 並行驗收

- [x] P1 本輪四版 12 方向 Dashboard／Datasource／獨立 Alert 回放通過。另驗還原、機密補值、DS_ 固定引用、Mixed、Library Panel 和 Viewer 拒絕。見[驗收矩陣](2026-12-28-replay.md)。
- [x] P2 本輪修正 Access 錯誤 fallback、Alert 404 和 GET 429，macOS 及 Linux 皆跑過 profile 和雙向回放。Windows 尚未驗證。
- [x] P3 將 429 集中到共用 client。平行 summary 的單張面板 GET 與 502–504 共用三次請求上限。下方長期工作仍以各自範圍判定，未涵蓋的情境不勾選。
- [x] 提交前審查以 CLI 搭配本機 HTTP 重現混合錯誤發出九次 GET、組織 403 仍成功、非字串 folderUid 誤判一致。修正後分別在第三次回報 503、直接回報 403、拒絕格式錯誤。

## 0b8182af 後續 · 面板搬移驗收

- [x] A3／M4 部分完成。Classic diff 可沿用匯入的 `--map-datasource OLD=NEW`。省略時保留嚴格比較。錯誤及未用對應在連線前拒絕，查詢差異仍可見，原檔不變。目標資料來源可用性由匯入預覽檢查。
- [x] Dashboard diff 與 history diff 的文字及 JSON `diffText` 現在遵守 `--context-lines`。保留既有退出碼。有差異時一般 diff 回傳 1，history diff 成功產生報告回傳 0，腳本可讀取 `rows[].status`。
- [x] macOS 實際 CLI 搭配本機 HTTP fixture 與歷史檔案，含中文及空白路徑。Rust 全套 2,267 通過、1 忽略，Clippy、fmt、文件契約、man、HTML、AI workflow 與 49 項 Python 文件測試通過。本輪未連真實 Grafana。

接續順序依使用情境排列。先補 A3／M4 的 Classic、v2 與跨版本回放，並依 A1 記錄實測 API。再處理 M3 引用辨識、R1 覆寫回復和 D1 權限診斷。B1 請求量與 429、T1 跨平台驗收及 T2 共用邏輯仍待下方各項證據。

2026-12-26 · 定案。基線見 [上一輪相容性報告](2026-12-26-upstream-review.md)。保留 dev 既有提交與未提交工作。限隔離 Lab，禁止外部程式碼分享、推送和發布。

## 文件與 CLI 說明同步 · 基線 cce9ba78

- [x] dev 首輪 CI 52152858314 發現 Python 文件契約缺漏與 Clippy 1.101 測試模組順序問題。補齊雙語範例用途、章節導覽及報告輸入說明，重新產生文件。測試模組移至檔末，依 Black 換行，保留原驗證條件。

- [x] 核對 Rust 入口、資源操作與 API 選擇，校正架構與維護文件。同步中英文手冊、命令參考、README 及產生的 man／HTML。
- [x] 依公開命令樹檢查分組、Usage、參數說明與範例。實際 CLI 驗證根命令及 151 條公開路徑的 `-h`、`--help`，另驗證 6 條 `--help-full` 與 26 條 `--help-schema`。711 個去重範例通過解析，未逐條執行。
- [x] 接回既有 `dashboard clone-folder`，修正四類 Access 匯入的本機來源選擇。短效 HTTP fixture 驗證未確認時零請求、資料夾預覽只有 GET、無本機備份時停止。未寫入真實 Grafana。
- [x] Rust build、fmt、Clippy、完整測試（2265 通過、1 忽略）、文件契約、man-check、html-check、quality-ai-workflow 與 diff 檢查通過。

## 設計總綱 · 工程師選操作，工具負責 API 相容性

日常操作只需要知道要處理的資源、目標和目的。例如備份 Dashboard 時，工程師選擇備份或分享、是否讓接收端重選資料來源。CLI 負責選擇能完整保留這些需求的 API。不要把版本探測、額外審核或新增旗標變成日常必經步驟。

### 所有資源共用的決策原則

1. **先看操作，再看版本。** Grafana 發行版、各資源 API 版本與匯出檔案格式分開判斷。以實際執行個體、組織、namespace、身分和操作為準。清單可讀不代表單筆可讀或能寫入。版本矩陣用於選擇測試案例，不能取代能力確認。
2. **預設自動，保留明確選擇。** 優先使用已驗證且語意相符的穩定介面。Classic 仍是相容選項。只有對應資源及操作支援時才允許明確選用預覽 API。使用者指定的 API 或格式不可靜默替換。
3. **只在確定不支援時切換。** 自動模式下，選用集合的首頁或專用能力探測回傳 404，才考慮已驗證的替代方案。單筆 404、續頁 404、空清單、401／403、429、5xx、逾時和異常 JSON 都不能當成切換理由。不得跨組織、遺漏頁面或把讀取失敗當成空結果。
4. **保留資料與寫入邊界。** 只有能保留 UID、資料夾、資料來源引用、管理來源與必要欄位時才切換。預覽與執行使用同一套選擇規則。目標、版本或能力改變時先停止並提示重做預覽。送出寫入後不得改用其他 API 重送。
5. **簡單且可追查。** 沿用既有命令和輸出契約。一般成功輸出保持精簡，必要時說明採用的介面、原因與下一步。優先利用現有請求，不為每張面板重複探測。CI 可明確鎖定已支援的介面。

### 優先工作 · 先統一既有操作，再擴充種類

以下是規劃，尚未變更 CLI。現有 `status resource list` 對 Dashboard 依序嘗試 v2、v1、Classic，Folder 使用 v1、Classic。Preferences 固定 v1。Dashboard 自動匯入已有 v2 集合探測，缺少獨立 Classic 備份時不應強轉。這些差異應按操作保留。

- [ ] A1 盤點各命令的清單、單筆、匯出、比較、預覽及寫入，逐項記錄候選 API、識別方式、必要欄位、可切換條件與失敗輸出。先查 Dashboard、Folder 和 Datasource，再查 Alert、Access、Workspace 與 P3.5。
- [x] A2 優先驗證 `status resource get` 單筆 404 及清單續頁 404 的現有行為，補回歸測試。新舊介面可能回傳不同物件或欄位時，先列明對既有腳本的影響供 Ken 決定。
- [ ] A3 用相同備份跑 diff、預覽和隔離回放，覆蓋只有 v2、只有 Classic、兩者皆有、權限不足及預覽後目標漂移。確認不遺失資料、不重複寫入、沒有多餘的手動步驟。
- [x] A4 真實 CLI 驗收 Grafana 12.0.0、12.0.10、12.4.18、13.4.1，另以模擬端覆蓋分頁、錯誤及功能開關差異。同步維護雙語文件與相容性矩陣，記錄實際路徑、請求數、退出碼和未驗證項目。

## 下一階段待辦 · 工程師日常操作

### 2026-12-27 搬移與重跑

- [x] A 匯入可明確指定 datasource UID 對應，預覽與寫入同一內容，不動原檔或查詢文字。拒絕歧義、缺少目標和類型衝突。
- [x] B Classic 明確更新時略過內容及位置相同的目標。diff 區分僅版本差異，保留既有嚴格比較。
- [x] C v2 提示缺少的視覺化外掛，辨識舊式 datasource 變數。
- [x] D Classic 批次預覽彙整可獨立檢查的相依錯誤，失敗保持非零退出與零寫入。
- [x] E 四版隔離容器跑實際 CLI，重查來源、目的、重跑版本與拒絕情境，更新驗收紀錄。

12/28 實機驗收。以相同 CLI 在四版分別建立 Dashboard，兩次明確替換都維持 v1，文字修改才升到 v2，之後重跑維持 v2。資料夾均未移動。只改版本時預設 diff 回傳 1，`--ignore-version` 回傳 0，文字有改時仍能偵測。詳見[相容性矩陣](2026-12-26-upstream-review.md)。

Grafana 13.4.1 另驗 Classic 和 v2。缺來源 UID 時拒絕，明示 `--map-datasource old=stage` 後預覽、匯入及讀回成功，28 個備份檔逐位元組不變，保留查詢與面板設定。缺 demo-panel 時 v2 警示，未測第三方外掛渲染。只查 `-panel` 結尾的視覺化外掛，不新增必填流程。明確對應限非互動單組織。既有 diff 比較原檔，改綁後請帶相同對應重跑更新預覽。

末輪補測。Classic 同批重複非空 UID 在寫入前拒絕，互動選取只檢查已選檔案。明確改綁的預檢和寫入沿用同一份記憶體資料。強制 v2 和自動選路共用索引路徑檢查。這些收尾變更以 Rust 測試與短效 HTTP 模擬端複驗，未再次跑容器。

最終 `grafana-util` 模擬端 16 案，另有相對路徑完整備份及 raw 的 4 案。涵蓋多張缺少來源與外掛、403、型別不符、舊式變數、改綁後不重寫、v2 警示、重複 UID、索引符號連結。Rust 目錄 `cargo test --locked -j 2 --quiet -- --test-threads=3` 共 2,261 通過、1 忽略。另通過 `cargo build --locked -j 2 --bin grafana-util`、`cargo fmt --check`、`cargo clippy --locked -j 2 --all-targets -- -D warnings`、根目錄 `make man html quality-docs-surface man-check html-check quality-ai-workflow` 和 `git diff --check`。額外的 `cargo check --no-default-features` 有 16 項未用程式碼等警告。

### 2026-12-27 未提交程式碼交叉審查

- [x] 以 HEAD 為界。初次送審 200 個程式、測試、建置與契約檔案的脫敏差異，AGY 看 Dashboard，Claude 看其餘項目。排除本機設定、追蹤筆記、使用文件及產物。兩者另核對最小修正方案。
- [x] 本機先重現再修正。v2 自動選路限制在盤點目錄。Classic 資料夾比對獨立讀取索引，更新核對 UID、正整數 ID 及版本。預覽核對僅具名稱的資料來源。`list --output-columns all` 讀取明細時檢查 ownership 來源，精簡表格不加查詢。
- [x] Alert 完整備份比對索引種類和識別值。Workspace 移除 Dashboard 備份 ID、版本，計畫顯示規則有註解或路由時避免隱式清除。原生單筆寫入要有相符資源回應並讀回，傳輸錯誤遮蔽 URL 查詢、片段及登入資訊。
- [x] Docker Grafana 13.4.1 真實 CLI 驗收 Variable、AlertRule、RecordingRule、RuleSequence 建立、更新、重跑、拒絕舊指紋及還原。CLI loopback 模擬 9 案，另有清單 21 案。Rust 全套 2,246 通過、1 忽略。Python 變更的 4 個測試模組共 31 項通過。build、fmt、Clippy、man、HTML、文件與工作流程檢查通過。

保留取捨。批次計畫沿用操作人選擇的 profile，沒有單筆指紋綁定。大小寫碰撞仍拒絕匯出，避免跨檔案系統覆蓋。未證實歷史清單可用 null 代表空集合，不放寬解析。

末輪 AGY、Claude 都收到本輪修補的脫敏差異。AGY 提出的資料夾參數組合已由 CLI 拒絕。另以合成計畫重現包裝格式的 live Alert 註解漏檢，修正後兩種格式都在連線前拒絕。Claude 提醒的 datasource 名稱過期時沿用 UID 優先查詢。未擴充舊式 `[[ds]]` 變數解析。

重跑方式。Rust 目錄執行 `cargo build --locked -j 2 --bin grafana-util`、`cargo test --locked -j 2 --quiet -- --test-threads=3`、`cargo clippy --locked -j 2 --all-targets -- -D warnings`、`cargo fmt --check`。Python 目錄執行 `PYENV_VERSION=3.12.13 PYTHONPATH=. poetry run python -m unittest tests.test_python_datasource_client tests.test_python_docgen_landing tests.test_python_live_smoke_scripts tests.test_python_packaging`。根目錄執行 `make man html quality-docs-surface man-check html-check quality-ai-workflow`、`git diff --check`。

### 2026-12-27 收斂驗收

- [x] Grafana 13.4.1 跨組織。相同 datasource UID 但 Prometheus 與 Loki 不符時拒絕。Basic 指定組織及 Editor token 更新後重跑版本穩定，來源不變。None 讀取與 Viewer 寫入 403，重複建立 409，均未改動。Viewer 可預覽新增。
- [x] Classic 共用外掛檢查。13.4.1 實機正常及折疊列內面板讀回一致，缺少外掛的預覽與匯入均指出 UID 和外掛且未建立。CLI 模擬 14 例含異常清單及 401、403、404、500，每批查一次。原生 v2 實機保留模擬外掛設定，重跑 no_change，未檢查安裝或渲染。
- [x] 分次預覽與執行。CLI 模擬預覽讀 v6、執行讀 v7，Classic 用目標 ID 和 v7、overwrite=false，v2 用 resourceVersion 7。競爭更新至 v8 時 412／409 均停止且不重送。四版實機建立、替換及重跑見[矩陣](2026-12-26-upstream-review.md)。獨立預覽不保存狀態，跨命令比對識別碼留待決策。

獨立複查補正 Classic 更新預覽接受無效目標版本的問題。實際 CLI 模擬端 8 例，缺值、零、字串皆在預覽和匯入拒絕且無寫入，正整數預覽不寫、匯入一次。此補正後重跑模擬端及 Rust 測試，未重跑容器。

驗證通過。Rust 目錄執行 `cargo build --locked -j 2 --bin grafana-util`、`cargo test --locked -j 2 --quiet -- --test-threads=3`（2,236 通過，1 忽略）、`cargo clippy --locked -j 2 --all-targets -- -D warnings`、`cargo fmt --check`。根目錄執行 `make man html quality-docs-surface man-check html-check quality-ai-workflow` 和 `git diff --check`。本輪未改或重測 Python。

### 2026-12-27 核心功能並行驗收

- [x] A 組。互動匯入確認後重查已檢視目標。實際 CLI 加 PTY 模擬端 21 組涵蓋 Classic/v2 版本、管理來源、存在狀態、拒絕及衝突。Classic 另驗 3 組，更新使用目標 ID 和版本、overwrite=false，最後 409 不重送。獨立執行的 dry-run 不會保存版本鎖。
- [x] B 組。Classic 匯入會用匯出清單補足缺少的 datasource 類型，拒絕重複 UID、已知類型不符及目標缺少必要類型。CLI 模擬端 18 例，16 例在寫入前停止，手動改副本後預覽零寫入，執行一次 POST。來源只提供 UID 且無清單仍僅比對 UID。
- [x] C 組。有索引的 Classic raw 核對 Folder UID、父層、完整路徑和內嵌欄位。CLI 模擬端 7 組預覽均零寫入。兩個不同父層的同名資料夾可正確建立，5 組衝突拒絕。模擬執行 4 筆資料夾、2 筆 Dashboard。
- [x] D 組。12.4.18、13.4.1 實機雙向搬移。13 匯出雙軌到 12 選 Classic，反向讀回 13 核對樣本 v2 spec 相同。v2-only 到 12 拒絕，13 原生 v2 重跑 no_change。Classic 明示更新首次重跑可能增加版本。無根索引雙軌誤掃 v2 已修，實際 CLI 模擬集合 404 驗證預覽零寫入、實寫只送一次 Classic POST。
- [x] 主線。status live 模擬端 401、403、404、429、503 和 200 異常結構，JSON、文字、YAML 共 18 例。修正前回報伺服器原文，修正後測試敏感字串均未出現，保留 HTTP 診斷。成功產出報告仍退出 0，需判讀各領域狀態。

| 真實 Grafana 容器 | 同版本 Classic 僅新增 | 還原前插入競爭寫入 | 正常明示更新及還原 |
| --- | --- | --- | --- |
| 12.0.0、12.0.10、12.4.18 | 412，保留原內容 | 412，保留較新版本 | 通過 |
| 13.4.1 | 409，保留原內容 | 409，保留較新版本 | 通過 |

僅新增不帶備份版本。還原前比較當前 ID、版本和資料夾，沿用同次預覽讀到的歷史內容，以目標 ID、版本和 overwrite=false 寫入。另以測試覆蓋相同 UID、相同版本但 ID 已變。容器均使用合成資料。跨組織權限組合、不同外掛、跨命令鎖與批次自動回滾未納入這輪。

獨立回讀後補強：互動匯入阻止確認已選且檢查失敗的項目，跨組織選擇只採用已發現的原始檔案路徑。兩項以 Rust 回歸測試核對。還原增加 ID 比對及重用歷史內容後，另在 13.4.1 重測正常與競爭寫入，兩例各讀當前狀態兩次、歷史一次、POST 一次。

最終驗證：Rust 目錄 `cargo build --locked -j 2 --bin grafana-util`、`cargo test --locked -j 2 --quiet -- --test-threads=3`（2,234 通過，1 項手動 Keychain 測試略過）、`cargo clippy --locked -j 2 --all-targets -- -D warnings`、`cargo fmt --check`，根目錄 `make man html quality-docs-surface man-check html-check quality-ai-workflow`、`git diff --check` 通過。

聚焦查詢、診斷、備份、比較、搬移、還原。以下 P0～P2 表示優先順序，沿用原有 A1～A4、P3.5 等工作編號。先驗收既有能力，有可重現的缺口再修改。日常流程不增加簽核、必填對照檔或版本參數。

### P0 · 先讓同一份匯出能跨環境搬移並驗證結果

#### 2026-12-27 · Dashboard 第一批實機驗收

以下用本機編譯的 `grafana-util`、獨立 Docker 容器及合成面板。未連既有服務。初次預覽漏報缺少的資料來源，且 `--ensure-folders` 寫入未帶 folderUid。已加入失敗測試並修正。這一批涵蓋 Classic raw，其他資源及原生 v2 待續。

| 測試端 | 已驗證結果 |
| --- | --- |
| 12.0.0 | 匯出含兩層資料夾的面板。反向讀入 13.4.1 匯出，先提示候選，再明確修改副本引用。指定更新成功，面板版本由 1 變 2。 |
| 12.0.10、12.4.18 | 讀入改名後的 12.0.0 匯出，預覽列出兩個缺少的資料夾。確認目標清單仍空，再建立、讀回、重跑預覽。 |
| 13.4.1 | 目標缺少來源 UID 時退出 1，僅提示同名同類型的唯一候選。明確修改副本後，從 raw 子目錄建立，另從改名後的完整目錄更新。缺少的 Dashboard 以 v2 單筆 404 結束。 |

- M1、M2 驗收用 `dashboard import ./mapped --profile stage --dry-run --ensure-folders --output-format json`。確認後只在隔離環境移除 `--dry-run --output-format json`。核對兩層路徑、面板 UID、查詢、目標來源 UID。重跑建立預覽為 `blocked-existing`，沒有自動覆寫。未指定 `--ensure-folders` 時保留 General 預設，JSON 分列來源與預計寫入路徑。
- A2 用 HTTP fixture 驗證集合可讀時保留單筆 404，續頁 404 回報不完整。單筆找不到時新增同版本集合 `GET ?limit=1`，僅集合 404 才可切換。集合被拒絕時會回報該錯誤。明確指定的介面不變。
- 模擬與檔案測試另涵蓋同 UID 異類型、多候選、同 UID 資料夾衝突、改名後前綴不符及路徑跳脫。原始相對路徑須能從索引辨認。未放寬外部絕對路徑限制。
- M4 修正 `dashboard diff` 未使用 raw 索引造成的資料夾誤報。最終 CLI 在 12.0.10、12.4.18、13.4.1 比對各 1 張，均 0 差異。反向更新 12.0.0 後 diff 退出 1，逐欄比對只剩真實版本差異（伺服器 2、備份 1）。
- 驗證通過 `cargo test -j 2 --quiet`（2,199 通過、1 忽略）、`cargo build -j 2 --quiet --bin grafana-util`、`cargo clippy -j 2 --all-targets --quiet -- -D warnings`、`cargo fmt --check`、`make quality-docs-surface`、`make man-check`、`make html-check`、`make quality-ai-workflow` 及 `git diff --check`。
- 後續仍需驗證多組織、動態來源、跨資源引用、原生 v2、Datasource 及 Alert 往返與重跑。唯一候選不自動改綁。

#### 2026-12-27 · 第二批執行清單

- [x] 1. 用隔離的 12.0.0、12.0.10、12.4.18、13.4.1 核對原生 v2 匯出、預覽、建立、讀回及重跑。只有 v2 且目標不支援時不得降級寫入。
- [x] 2. 核對 Classic 與 v2 的固定、變數及混合來源，保留動態引用，缺少固定 UID 或類型衝突時預覽與寫入一致。
- [x] 3. 核對 Panel、Variable、Library Panel、Alert 跨資源引用，區分引用缺失、讀取失敗與獨立規則，Dashboard 搬移不能改寫 Alert。
- [x] 4. Datasource 匯出、預覽、匯入、diff、讀回與重跑，檢查 UID、類型、設定及密鑰限制。
- [x] 5. Alert 規則匯出、預覽、匯入、diff、讀回與重跑，檢查資料夾、來源、查詢、面板關聯及獨立規則。
- [x] 6. 先重現再修正，補齊回歸、操作說明、版本紀錄。完成 Rust 建置、測試、lint、文件檢查，清理本輪 Lab。

**實機結果**。使用 5 個隔離容器，13.4.1 分開來源及目標。合成資料為一個 Prometheus 設定、混合面板、來源變數、共用面板和兩條暫停的規則。未連外部資料庫或驗證通知送達。

| 目標 | Dashboard | Datasource 與 Alert |
| --- | --- | --- |
| 12.0.0 | 純 v2 預覽和寫入皆拒絕，讀回確認無變更。Classic 可還原混合來源與 Library Panel。重複更新後只有版本號不同。 | 來源及兩條規則首次搬移 diff 相同。完整 Alert 的 `empty` 接收器原會在寫入時回傳 400，修正後預覽及寫入前都會停止。 |
| 12.0.10 | 純 v2 拒絕，Classic 首次搬移零差異。 | 來源及兩條規則零差異。完整 Alert 預覽提示缺少接收器。另驗證密鑰未匯出明文，缺少密鑰無法建立，提供 `--secret-values-file` 後讀回已設定。 |
| 12.4.18 | 純 v2 拒絕，Classic 首次搬移零差異。 | 來源及兩條規則零差異。完整 Alert 預覽可讀。 |
| 13.4.1 | 原生 v2 保留固定 UID 與 `${source}`，重跑為 `no_change`，再次匯入未改變面板。從 12.0.0 反向更新兩張 Classic 後 diff 退出 1，逐欄核對只有 version 不同。 | 兩方向來源與兩條規則均零差異。獨立規則未新增連結，另一條保留面板 UID 與 panel ID。 |

- 實際 CLI 使用 `dashboard export --native`、`dashboard import ./dashboard/resource-v2 --dry-run`、`dashboard import ./dashboard --ensure-folders --dry-run`、`datasource import ./datasource --dry-run`、`alert import ./alert/raw/rules --dry-run`，各自指定測試 profile。只在 Lab 移除預覽旗標。重跑預覽檢查既有資源，明確更新才用 `--replace-existing`。規則及來源使用 `diff --output-format json`，另經 API 核對查詢及設定。
- 實機驗證缺少 Library Panel 時停止，補齊後 Classic 和 v2 都可讀回同一 UID，Alert 前後相同。Classic 已存在的面板照舊要求明確覆寫，未指定時實機回傳 412。未自動建立 Library Panel 或改綁來源。
- 模擬測試覆蓋 Library Panel 權限拒絕、500、異常回應、重複查詢、v2 跨組織拒絕、類型衝突與動態來源。額外修正 Alert 和 Datasource 零差異 JSON 尾端夾帶文字，新增 `rust/tests/diff_json_stdout.rs` 用 CLI 解析完整 stdout。
- 本輪 `cargo test -j 2 --quiet` 通過 2,205、忽略 1。`cargo build --bin grafana-util`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`make quality-docs-surface`、`make man-check`、`make html-check`、`make quality-ai-workflow` 及 `git diff --check` 通過。容器已移除。
- 剩餘範圍包括多組織實機、更多外掛與變數組合、完整通知政策遷移。此批只核對規則與目標欠缺 `empty` 接收器的情境。

#### P0 後續工作與完成條件

**第一個案例**配合 A1、A2，在隔離 Lab 建立兩個測試 profile，使用同名同類型但 UID 不同的 Datasource、一個巢狀 Folder 和引用該來源的 Dashboard。以下使用[現有匯出](../docs/commands/en/dashboard-export.md)和[匯入預覽](../docs/commands/en/dashboard-import.md)，只寫本機新目錄。

```sh
grafana-util dashboard export --profile dev --output-dir ./backup
grafana-util dashboard import ./backup --profile stage --dry-run
```

- [x] M1 核對來源與目標的組織、namespace、UID 和類型。優先驗證明確指定的對應，再找相符 UID。UID 不同且名稱與類型唯一相符時列為建議，確認是否可安全自動套用前不改寫。測試同名多筆、同 UID 異類型、來源缺失及無權讀取，逐筆說明需補的資訊。
- [x] M2 用 Folder UID、父層與完整路徑分辨同名資料夾，列出可沿用、需建立或有衝突的項目。以 Dashboard UID 核對新增、更新、無變更、略過或阻擋。保留既有覆寫選項與受管資源限制。驗收預覽零遠端寫入，無歧義時不要求額外步驟。
- [ ] M3 追蹤 Panel、Variable、混合資料來源、Library Panel 和 Alert 引用。區分匯出範圍外、確定缺失與無法查證，指出受影響的物件和修正方式。獨立 Alert 可沒有 Dashboard 連結，搬移 Dashboard 不連帶修改 Alert。
- [ ] M4 接續 A3、A4，分別驗收 Dashboard、Datasource、Alert 支援的匯出、diff、預覽、隔離匯入、讀回與重跑。逐類記錄可還原、需另補及僅供分享或查閱的欄位與檔案。涵蓋 Classic、v2、跨版雙向、空資料、缺檔及遮蔽的密鑰。`prompt/` 留給 Grafana UI 匯入。核對 UID、Folder、查詢、變數與引用，排除已記錄的伺服器產生欄位後，重跑不得重複建立或產生非預期差異。

驗收紀錄分列真實 Grafana 與模擬端，附來源及目標版本、命令、預覽判斷、實際寫入數與讀回差異。若不能完整還原，寫入前說明限制，不能把未驗證項目列為成功。

### P1 · 回復、診斷、批次效能與管理來源

#### 執行順序與驗收

- [x] R1a 以 Grafana 13.4.1 的 CustomVariable 驗收單筆備份與手動回復。建立、預覽、更新、還原、重跑皆使用 `grafana-util workspace import-resource`。同一輸入在目標改動再還原後，舊 fingerprint 仍被拒絕，未建立多餘備份。舊檔及不存在的父目錄都在更新前停止，已補錯誤提示。核對舊 spec、UID、Unix 權限及還原後 unchanged。未實測磁碟寫滿或規則回復。
- 2026-12-27 驗證通過 `cargo test --lib resource::import::tests`（4 項，含模擬 HTTP 409、412、408、500）、build、Clippy 全目標、fmt、雙語 man 與 HTML 產生及檢查、quality-docs-surface、quality-ai-workflow、git diff --check。錯誤後保留備份，未自動重送。
- [x] R1b 完成三類批次中斷與選擇性回復驗收。沿用覆寫前自行匯出及單張歷史還原，未新增必填旗標、自動備份或自動回滾。
- [x] D1a 限 `workspace import-resource` 的匯入失敗診斷。區分預檢未寫入、明確拒絕、寫入結果未確認及讀回失敗。保留原有退出碼與單次寫入。
  - 2026-12-27 實際 CLI 搭配短效 HTTP 模擬端驗收 11 例。401、403、集合 404、429、503、無效 JSON 和逾時預檢均未寫入。寫入 403 只送一次 PUT。寫入逾時、無效 JSON、讀回 403 均為一次 PUT 後一次 GET。錯誤退出 1，stdout 為空，未輸出測試敏感字串。未用真實 Grafana 模擬故障。
  - `cargo test --lib resource::import::tests` 5 項通過，CLI build、fmt、Clippy lib、git diff --check 通過。下一步 B1a 先量測，有實際瓶頸才調整。
- [x] B1a · 2026-12-27 建立 Dashboard 小批和跨頁基準。實際 debug CLI 搭配本機 HTTP 模擬端，每張一個 panel，共用一個 datasource，無子資料夾，權限清單為空。三輪共 30 次命令均退出 0，清單、匯出 raw/index.json、比較及預覽的 UID 與順序均符合輸入，單次命令內未重複請求相同 URL。
  - 下表各格依序為 GET 數、耗時中位數（秒，含啟動）、峰值 RSS 中位數（MiB，macOS `/usr/bin/time -l`）。

  | dashboard 子命令 | 10 張 | 501 張 |
  | --- | --- | --- |
  | list --output-format table --output-columns uid --no-header | 2 / 0.014 / 24.3 | 3 / 0.016 / 26.0 |
  | list --output-format json | 13 / 0.015 / 25.1 | 505 / 0.101 / 28.1 |
  | export --output-dir DIR --overwrite | 23 / 0.133 / 30.0 | 1006 / 5.958 / 34.1 |
  | diff DIR --output-format json | 10 / 0.024 / 25.3 | 501 / 0.282 / 27.0 |
  | import DIR --dry-run --replace-existing --output-format json | 12 / 0.023 / 27.0 | 504 / 0.368 / 30.3 |

  - 匯出取 501 份內容及 501 份權限，另查兩頁搜尋、組織和資料來源。未發現可直接省略的重查，保留現有行為。此基準未隔離磁碟耗時，不能推估真實 Grafana 效能。429 與寫入重試仍列 B1。
- [x] P3.5 完成受管資源識別、覆寫保護與按需查詢。版本和驗收邊界見下方。

R1b 實機紀錄 · 2026-12-27。隔離 Grafana 13.4.1，每組三筆。先匯出，再以 `grafana-util <資源> import <目錄> --replace-existing --dry-run` 預覽，移除預覽旗標後第二筆因標題過長、URL 不合法或規則期間格式錯誤被伺服器拒絕。預覽不涵蓋所有伺服器檢查。修正前失敗訊息缺少批次進度。修正後 stderr 顯示第一筆收到成功回應、第二筆中斷、後續一筆未嘗試，保留 HTTP 400 與退出碼 1。失敗筆仍須讀回。計數限本批次，不包含建資料夾等副作用。

| 資源 | 既有回復方式 | 本輪結果 |
| --- | --- | --- |
| Dashboard | Classic raw 單張備份或 history restore | 兩種皆讀回成功。另以版本 9 預覽還原，確認後帶 --yes，版本 10 變 11，其餘兩張維持版本 3。diff 退出 1，逐欄比對僅版本不同。 |
| Datasource | 以匯出副本只保留第一筆，同步調整 datasourceCount | URL 復原，diff 三筆相同。密鑰須另外提供，見第二批。 |
| Alert | 複製第一筆 raw/rules 檔至空目錄再匯入 | 三條暫停的獨立規則 diff 相同。綁定規則往返見第二批，未演練通知設定回復。 |

回歸測試涵蓋略過、失敗位置、控制字元與未嘗試計數。Rust build、cargo test -j 2（2,208 通過、1 忽略）、Clippy 全目標、fmt、man/html 產生與檢查、quality-docs-surface、quality-ai-workflow 及 git diff --check 通過。原生 v2 沿用專用報告，未在本批重測。下一步 D1a。

- [ ] R1 評估覆寫前備份。以 [workspace import-resource](../docs/commands/en/workspace-import-resource.md) 單筆更新的 `--backup-file`、`--if-match` 為參考，逐類確認能否保存前一版。演練備份檔已存在、備份失敗、部分成功和回復前版本漂移。要求備份時若保存失敗，停止對應寫入。保護敏感檔案，列出已變更、未處理、不可回復項目，驗證可先預覽再手動回復並讀回。
- [ ] D1 優先沿用 [status live](../docs/commands/en/status.md) 的 Dashboard、Datasource、Alert、Access 四類檢查。核對連線、Grafana 版本、驗證身分、各操作可用 API 與權限，Provisioning 按需查。區分未探測、未支援、拒絕、限流和服務異常，沿用 A2 的 404 規則。驗收文字能指出下一步，JSON 與退出碼可供腳本判斷，輸出不含憑證或原始敏感回應。
- [ ] B1 以固定小批及多頁大量資料量測 list、export、diff、dry-run 的請求數、耗時與峰值記憶體。優先消除重複探測及逐筆重查，再評估有限並行。以相同資料比較前後結果，驗證不漏頁、不重複、順序穩定、429 有界重試且不盲目重送寫入。

Provisioning 依下方 P3.5a～c 執行，先查單張管理來源與覆寫限制，再評估批次清單和同步異常查詢。

### P2 · 跨平台驗收與維護成本

- [ ] T1 在 Windows、Linux、macOS 用相同測試資料走 profile、匯出、diff、預覽及讀回。核對空白與中文路徑、分隔符號、換行、檔案權限、JSON 和退出碼。按實測系統與架構記錄結果，缺少執行環境者標為未驗證。
- [ ] T2 依 A1 與 M1～M4 發現的實際重複邏輯，優先檢視 Dashboard 自動匯入、匯出範圍和 resource runtime。先固定選路、分頁、錯誤和序列化測試，再小步抽出語意相同的部分。保留資源特有規則，以相同 CLI 輸出及請求驗證相容性。

### 待決策與暫緩範圍

- M1 驗收後再決定同名同類型的唯一候選能否自動改綁，以及何時必須提供明確對應。避免同名但指向不同資料的來源被誤用。
- R1、D1 驗收後，以能否減少實際步驟判斷是否值得新增 `backup`、`restore`、`doctor`。三者僅為提案，優先複用既有命令。跨資源自動回滾另行評估。
- 暫緩完整 GitOps 平台、多人簽核、企業政策引擎、通知設定集中管理、Notebook 編輯、短網址管理、自建排程和常駐服務。

## 既有階段與驗收

- P2 保留 Classic 和 App Platform 介面差異，共用錯誤分類、分頁和身分驗證。只有選用清單首頁 404 才容許 fallback。預覽與執行共用驗證，避免誤寫及盲目重試。
- P3 先完成全域變數與新版規則的唯讀 kinds、list、get。再分期實作安全匯出、本機 diff、經過漂移檢查的匯入與讀回。敏感資源另作審核。
- CI 保留確切版本，增加上游新版本提醒。驗證真實 CLI、授權拒絕、異常回應、分頁、識別及重跑。

## P3.5 · Provisioning 維運查詢待辦 · 2026-12-26

P3.5d 暫停。核心需求為匯出、匯入和防止覆寫受管 Dashboard。Git Sync 由 Grafana 負責。已移除本輪專用容器與網路，未註冊 Repository 或觸發同步。P3.5c 既有唯讀查詢暫留，不擴充。

下一輪聚焦同一份備份在預覽後目標權限、版本或管理來源改變時的覆寫保護（A3、M2），其次為跨組織相同 UID 不同資料來源類型（M1）及回復前版本漂移（R1）。

B1 補驗實際 CLI 與短效 HTTP 模擬端。summary 單張讀取連續 429 最多三次，其餘受測 get、list、export、diff 和匯入預覽首次 429 即失敗。覆寫 POST 429 只送一次，退出 1。未驗 Retry-After。

2026-12-27 並行驗收單張與批次來源、Classic 和 resource-v2 的目標覆寫檢查、同步歷史關聯。先重現再修正，整合後用實際 CLI 驗證拒絕時零寫入、一般目標仍可用及敏感資訊不外洩。通知設定、短網址與 Notebook 暫緩。

現況：`rust/src/commands/dashboard/list/source_metadata.rs` 已共用管理來源判斷。`dashboard/import/target.rs` 對 Git Sync、檔案佈建設定直接寫入阻擋，對來源不明的受管項目提供警告。以下先驗收既有流程，有缺口才補，不另加核准步驟。

- [x] P3.5a 單張 `dashboard get UID --ownership`、批次 `dashboard list --output-columns uid,ownership`。每張查一次，不需讀取 datasource。一般清單不增加請求。來源證據只列出欄位存在與否。完整草稿與原始資源仍可能含敏感資料。
- [x] P3.5b Classic plan 補查搜尋漏列的 UID，覆寫直接核對目標。受管目標回來源修改。v2 用 import --dry-run，辨識 repoName 和 managerId，預覽與更新都要求現有版本。Classic 缺少 meta 時保留既有判定，讀取和 POST 之間仍有並行修改風險。
- [x] P3.5c `status resource list repositories --api-mode v1beta1` 及 `get repositories/NAME` 使用 [Repository.status.sync](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/provisioning/kinds/repository.cue#L161-L181)。[Job 與 HistoricJob](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/provisioning/kinds/job.cue#L168-L229) 的 repository 是可選名稱，工作有多種動作，不能用同名最新工作推論同步結果。只回報原生狀態、數值時間與固定錯誤類別，無法辨認則 unknown。不讀工作歷史或設定，不增加日常探測。

| 隔離 Grafana OSS | 檔案佈建單張、批次、Classic 覆寫預覽 | provisioning v1beta1 repositories / jobs / historicjobs |
| --- | --- | --- |
| 12.0.0 | file-provisioned，blocked=1 | 皆 404，CLI 查詢退出 1 |
| 12.4.18 | file-provisioned，blocked=1 | 皆 404，CLI 查詢退出 1 |
| 13.4.1 | file-provisioned，blocked=1 | 皆 200，儲存庫清單為空，歷史 items 為 null |

實際 CLI 搭配 loopback 模擬端驗收來源 24 例、Classic 23 例、v2 10 例、Repository 13 例。涵蓋跨頁、第二頁失敗、拒絕、異常 JSON 結構、受管阻擋、正常寫入次數及遮蔽。實機只查詢和預覽，未建立 Git Sync、觸發同步或實寫受管目標。404 未區分功能關閉或版本缺少端點。

全套測試重現並行 publish 同時取得相同暫存目錄，互相覆寫或清理。改用既有 dialoguer 依賴的 tempfile 建立各自目錄，沿用同一 Cargo.lock。

整合驗證通過：`cd rust && cargo test -j 2 --quiet -- --test-threads=3` 共 2,221 項通過，略過 1 項手動 macOS Keychain 測試。另通過 `cargo build --locked -j 2 --bin grafana-util`、`cargo fmt --check`、`cargo clippy --locked --all-targets -j 2 -- -D warnings`、`make man html quality-docs-surface quality-ai-workflow man-check html-check`、`git diff --check`。

## 審查決議

AGY 和 Claude 官方 CLI 在兩個空目錄各自收到公開 API 和抽象待辦。未提供 repo、實例設定、機密、原始碼或客戶資料。AGY 建議固定版 CI 與唯讀層一起落地，寫入防護放在匯入前。Claude 建議先用一種規則驗證共用層，再擴充其他種類，分頁中斷應整批失敗，輸出採欄位白名單。兩者都要求審查目標漂移、重跑及敏感資訊。

整合決定如下。

1. 先完成一組可驗證的唯讀能力，沿用現有 HTTP 與 App Platform 驗證。直接用官方 tag 的 variable 和 rules schema 查核。v2 variables 走穩定介面，三種規則僅明示 v1beta1。保留 Classic alert-rules 與既有 auto get 相容行為。新種類不得 fallback。保留現有退出碼，診斷區分 HTTP 和格式錯誤。
2. 本輪只交付識別資料，排除完整 spec、查詢、任意 annotation、狀態與密鑰。失效 token 或分頁失敗即停止，讓操作者重讀，避免不同快照混在一起。固定版測試擋回歸，新版提醒不自動改 pin。
3. 後續分期，避免在沒有復原與安全契約前寫入。涉及改變既有選擇器和自動降級語義時，另請 Ken 決定。

## 工作與驗收

- [x] P2.1 由同一份種類定義驅動 selectors、describe、list 和 get。保護錯版、名稱、namespace、分頁循環與頁數上限。既有資源輸出保持相容。
- [x] P3.1 驗證 app-alert-rules、recording-rules、rule-sequences 與 variables。驗收所有格式的資料最小化、只送 GET、錯誤不輸出部分結果、真 CLI 與固定版 12.0.10、12.4.18、13.4.1。
- [x] CI 固定版本驗證連同 P3.1 交付。新版本提醒只讀官方 release 資料，排除預發行，不自動升級。後續再做 schema 漂移比對。
- [x] P3.2 匯出按資源分類欄位、排除敏感內容、固定排序、明示遮蔽及不可匯入。離線 diff 區分未知、未授權、刪除和無差異。已用合成敏感值和缺頁資料驗收。
- [x] P2.2 / P3.3 單筆匯入共用預覽與執行檢查。可用 `--if-match` 鎖定先前預覽的目標、org、namespace、folder、UID、resourceVersion。驗證 dry-run、409/412、timeout 後讀回、冪等重跑與回復。禁止自動重放非冪等操作。
- [x] P3.4 已評估通知設定、Provisioning、偏好、短網址、Notebook 的列舉、讀取、匯出、寫入與權限風險。

### P3.4 唯讀評估 · 2026-12-26

核對 [版本矩陣](2026-12-26-upstream-review.md)、官方 v13.4.1（`fe71560c`）權限和 schema，以及先前隔離 Lab 的 discovery 和 `GET ?limit=1` 首頁紀錄。初評時五類均未列為 CLI 支援種類。後續只加入穩定版 preferences v1 的識別資料查詢。一般使用者權限、完整分頁與整批還原未驗收。

| 一次性 Grafana 容器 | 實際 Rust CLI 驗收 |
| --- | --- |
| 13.4.1 | 以合成偏好驗證 `status resource list preferences` 的 text、table、JSON、YAML，並以清單名稱驗證 get 的 JSON。拒絕 legacy、快照匯出與原生偏好檔匯入。名稱可能識別擁有者。 |
| 12.4.18、12.0.10 | v1 清單 404，不回退到 alpha。 |
| 12.0.0 | 啟動初期另見 503，CLI 保留 HTTP 錯誤。測試端等待七秒後重查為 404，程式未增加自動重試。 |

四版都用測試服務帳號執行 `scripts/test-rust-live-grafana.sh` 的 check_resource_metadata 清單段落，未重跑整份整合腳本。測試只更新短效容器內合成帳號的偏好，CLI 未開放偏好寫入。

以 `/apis/{group}/{version}/namespaces/{namespace}/{resource}` 為集合路徑。GET 集合為列舉，GET 加 `/{name}` 為單筆。寫入動詞以 POST 集合、PUT 或 PATCH 單筆為主，仍受授權、功能開關與驗證限制。

| 上游路徑（省略 namespace 段） | 列舉、單讀與權限 | 匯出風險及建議 | 回寫邊界 |
| --- | --- | --- | --- |
| `notifications.alerting.grafana.app/v1beta1/configs` | 首頁陣列。列、讀均須 ConfigRead 及資源範圍。 | 高。只建議顯示有無外部同步，排除來源 UID、識別名與狀態訊息。[同步設定](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/alerting/notifications/kinds/v1beta1/externalAlertmanagerSync.cue) | 每組織一份，限獲授權者更新既有物件，服務身分負責建立，禁止刪除。ini 可覆蓋設定。[授權](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/pkg/registry/apps/alerting/notifications/config/authorize.go#L41-L69) |
| `provisioning.grafana.app/v1beta1/{connections,repositories}` | 首頁陣列。依種類要求 read。 | 高。只建議彙總，排除主機、分支、憑證及 webhook。[Connection](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/provisioning/kinds/connection.cue)、[Repository](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/provisioning/kinds/repository.cue) | create、write、delete 分權。秘密無法靠讀回補齊，設定變更可牽動同步，禁止通用還原。[權限表](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/pkg/registry/apis/provisioning/accesscontrol.go#L10-L28) |
| `provisioning.grafana.app/v1beta1/{jobs,historicjobs}` | jobs 首頁陣列，historicjobs 回傳 items 為 null，不能據此判定完整空清單。單讀依各自 read 權限。 | 高。只建議工作狀態統計，排除日誌、路徑與原始參數。 | [工作定義](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/provisioning/kinds/job.cue)含同步、遷移與刪除。不可重播。歷史工作一般角色只有讀取動作。 |
| `preferences.grafana.app/v1/preferences` | 首頁陣列。受呼叫者身分限制，使用者最多取排序前 25 個群組，非使用者僅取得組織設定。[範圍](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/pkg/registry/apis/preferences/store.go#L100-L117) | 中。可優先評估單一身分的非識別偏好白名單。排除使用者與團隊識別、首頁引用。[merged](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/preferences/kinds/manifest.cue#L30-L40) 是合併視圖。 | 只可針對真實 owner 項目。本人、團隊授權與組織管理者條件不同，更新可能建立資料，不得回寫 merged。[授權](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/pkg/registry/apis/preferences/utils/authorizer.go) |
| `shorturl.grafana.app/v1beta1/shorturls` | 首頁陣列。列舉須組織管理者，單筆 GET 和建立允許已登入身分。[授權](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/shorturl/pkg/app/authorizer.go#L25-L42) | 高。只建議統計，不輸出短碼、目標路徑或查詢參數。避免呼叫 goto 更新使用時間。[欄位](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/shorturl/kinds/shorturl.cue) | 更新或刪除要求管理者。避免批次還原造成既有連結指向錯誤。 |
| `dashboard.grafana.app/v2beta1/notebooks` | 僅 discovery 宣告 list/get。須啟用 DashboardNotebooks 且具備獨立讀權限，先前探測未涵蓋 v2beta1。[授權](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/pkg/registry/apis/dashboard/notebook_authorizer.go#L22-L57) | 高。[內容](https://github.com/grafana/grafana/blob/fe71560c5b99cec28dd57b2ebd72aae7bdd6212b/apps/dashboard/kinds/v2beta1/notebook_spec.cue#L12-L44)可含文字、程式碼與面板。預設不匯出內容或執行程式碼。 | create、write、delete 分權，不沿用 Dashboard 匯入或轉換。 |

12.0.0、12.0.10 的既有 discovery 未見這五類，12.4.18 僅見偏好 v1alpha1。13.4.1 另宣告通知設定與 Provisioning 的 v0alpha1 和偏好 v1alpha1。版本差異只代表當時 Lab 的可見範圍。未來若擴充，先做明確選取的唯讀查詢，缺權限、功能未開與缺頁須分開呈現。維持日常 status 預設四項。

## 補充決議 · Dashboard 分享匯出

依 Ken 補充，將官方版型與跨實例分享選項分開。依據 [13.4.1 分享匯出](https://github.com/grafana/grafana/blob/v13.4.1/public/app/features/dashboard-scene/sharing/ShareExportTab.tsx#L83-L192)、[官方轉換與標籤](https://github.com/grafana/grafana/blob/v13.4.1/public/app/features/dashboard-scene/scene/export/exporters.ts#L423-L609) 與配套測試。12.0 與 12.4 的 Grafana 前端可以序列化預覽版模型，CLI 維持穩定 API 範圍。原生備份和 portable-v2 不改。

- [x] 一次指定單一 UID 和 Classic 或 v2。未選跨實例分享時保留 datasource；選取後 Classic 用現有 __inputs，V2 依官方標籤、變數、巢狀區塊、註解及 Dashboard 特殊參照規則。獨立 JSON 不混入原生備份。前端專用的 library panel 轉換若無法安全對應，明確拒絕並說明替代方式。
- [x] 驗收實際 CLI 四種組合、來源不變、錯誤模式、檔案覆寫與 dry-run。前端的匯入選擇器未在本輪 UI 驗收範圍。

## 本輪交付與驗證

### P2.2 / P3.3 已完成 · 2026-12-26

`cargo build --locked --bin grafana-util`、`make quality-rust` 通過，2177 項通過、1 項忽略。告警整合測試曾在讀取請求時出現 WouldBlock，將測試端已接受的 socket 明設為阻塞後，單獨重跑三次均通過。已重新產生 man 和 HTML，quality-docs-surface、quality-ai-workflow、man-check、html-check、quality-architecture、quality-output-contracts 均通過。

Ken 補充以工程師日常易用為優先。另派獨立代理檢查重複審批。單筆由原生檔案辨識種類與 namespace，預設只讀，加 --apply 才寫入。避免另填人員、追蹤欄位和核准碼。保留既有批次流程與破壞性操作防護。

獨立審查發現摩擦集中在 workspace。舊的 preview 輸出檔預設為文字，apply 需要 JSON，又要理解多個確認旗標。現在 [preview](../docs/commands/zh-TW/workspace-preview.md) 加 `--save-plan plan.json` 保留畫面摘要並另存 JSON，拒絕覆寫。[apply](../docs/commands/zh-TW/workspace-apply.md) 用 `--live plan.json` 明示寫入。舊參數和 CI 留用，多個候選計畫不得自動挑選後寫入。批次需自行確認相同 profile，沒有套用單筆的指紋機制。刪資料夾及重設通知政策仍需各自授權。

[單筆匯入](../docs/commands/zh-TW/workspace-import-resource.md) 只收指定格式的完整 spec，拒收遮蔽清單。預設讀取當下目標，更新用伺服器的 resourceVersion，必須先建立新的明文備份。若需鎖定先前預覽，加 `--if-match`，檔案、目標或相依版本改變即停止。資料夾與相依規則在寫前再次讀取，跨資源沒有原子交易。預覽不代替伺服器最終驗證。依 [Grafana 13.4.1 查詢模型](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/ngalert/models/alert_query.go#L174-L235) 處理讀回時的預設值。

| 隔離驗證 | Variable v2、AlertRule / RecordingRule / RuleSequence v1beta1 |
| --- | --- |
| Grafana 12.0.0、12.0.10、12.4.18 | 四種檔案在預覽與執行均因前置 GET 404 停止，未驗證這些版本可寫入 |
| Grafana 13.4.1 | 四種均驗過預覽、建立、重跑、過期指紋拒絕、更新、讀回、以備份還原 |
| 本機 HTTP 模擬 | CLI 驗過 401、403、500、錯誤名稱、307 不轉送、逾時後僅讀回、重跑無寫入、拒絕覆寫備份與計畫，批次建立資料夾只送一次 POST。Rust 測試驗證 409、412 不重試及 408、500 讀回和狀態碼 |

驗證紀錄及合成腳本在 `/tmp/codex/grafana-utils/check/20261226T084304Z-import` 的 logs、import_lab.py 和 wire.py，系統可清除。

### P3.2 已完成 · 2026-12-26

沿用四種資源的 GET 和明示版本要求。新增 [export](../docs/commands/zh-TW/resource-export.md) 與 [diff](../docs/commands/zh-TW/resource-diff.md)。每檔限同一種類、namespace 與自訂來源代號。只保留識別、資料夾、版本及類型或結構摘要，排除查詢、任意標籤、自由註解與憑證。輸出依名稱排序，拒絕覆寫，明示 redacted 與不可匯入。只讀取 Grafana。

來源代號由操作者指定，離線無法驗證伺服器與身分。消失的名稱預設 unknown，只有在兩份完整讀取皆確認全權可見時才用 --full-visibility 判定 deleted。版本改變即算變更，unchanged 僅代表可見清單與版本一致。禁止將此檔作為寫入計畫。

- 高嚴重度回歸。獨立複核後以 CLI 重現 HTTP 206、剩餘一筆但缺續頁碼、負數與字串 remainingItemCount 都曾使第二份清單誤判刪除。共用 JSON HTTP 客戶端不要求 Range，現拒絕 206。App Platform 驗證續頁與剩餘數量。四例重跑均退出 1，紀錄 unknown，無部分項目，即使明示完整可見亦同。
- 真實容器使用暫存目錄的 lab.py、floor.py 驅動實際二進位。13.4.1 以合成資料驗證四類各兩次匯出及移除連線設定後離線比對。12.0.0、12.0.10、12.4.18 各四類均 404，退出 1、unknown、零項目。此輪只跑新功能，舊版完整矩陣見下節。
- HTTP fixture 的 wire.py、partial.py 驗證分頁與排序一致、空集合、401、403、404、500、非 JSON、部分資料和無網路 diff。失敗只寫狀態，401/403 為 unauthorized。單元測試另驗來源、版本、重複與不允許欄位。
- `cargo build --locked --bin grafana-util`、`make quality-rust` 通過。2170 項通過，依原設定忽略 1 個 Keychain 測試，fmt、Clippy 通過。補齊首次失敗的指令說明範例。`make man html`、`make -k quality-docs-surface quality-ai-workflow man-check html-check quality-architecture quality-output-contracts`、`git diff --check` 通過。架構仍有 5 個長檔警告。
- 變更在 rust/src/commands/resource/ 的 snapshot、cli_defs、help、mod、runtime 和測試，rust/src/grafana/ 的 http.rs、api/app_platform.rs，指令合約、雙語說明、維護紀錄及產生檔。新增兩份手冊使其他手冊的 HTML 側欄連結一併更新。
- 暫存紀錄 `/tmp/codex/grafana-utils/check/20261226T073645Z-snapshot`，保留腳本、官方型別與 logs，系統可清除。後續 P2.2 / P3.3 先界定可還原格式與目標漂移驗證，保留與上述唯讀清單的邊界。

### P2.1、P3.1 和單張儀表板分享

隔離容器、專用暫存與編譯產物已清理。保留 dev 原有 34 個本地提交與既有未追蹤目錄，未暫存、提交或推送。

本輪使用上次報告所列相同 tag。另對照 [Variable](https://github.com/grafana/grafana/blob/v13.4.1/apps/dashboard/kinds/globalvariable.cue)、[變數整合測試](https://github.com/grafana/grafana/blob/v13.4.1/pkg/tests/apis/dashboard/variables_test.go)、[規則 schema](https://github.com/grafana/grafana/tree/v13.4.1/apps/alerting/rules/kinds)、[匯入選項](https://github.com/grafana/grafana/blob/v13.4.1/public/app/features/manage-dashboards/import/utils/inputs.ts#L205-L344) 和 [資料來源套用](https://github.com/grafana/grafana/blob/v13.4.1/public/app/features/manage-dashboards/import/utils/inputs.ts#L543-L568)。AGY 和 Claude 審查的是前述抽象規劃。單張分享需求後來加入，由 Codex 另行獨立複查並由主線修正。

| 實際 CLI 經正式 OSS 容器 | 12.0.0 | 12.0.10 | 12.4.18 | 13.4.1 |
|---|---|---|---|---|
| Classic 單張原樣、外部分享、來源讀回 | 通過 | 通過 | 通過 | 通過 |
| 穩定 v2 單張匯出 | 兩模式 404 | 原樣 404 | 原樣 404 | 兩模式通過 |
| 新增四類資源 list | 404 | 404 | 404 | 通過，另驗有資料的 list 和 get |
| 完整 Rust live smoke | 本輪只跑上述項目，上輪刪 org 500 仍有影響 | 通過 | 通過 | 通過 |

CLI 只送 GET。Classic 單張使用 `/api/dashboards/uid/{uid}`，V2 使用 `/apis/dashboard.grafana.app/v2/namespaces/{ns}/dashboards/{uid}`。自動推算 namespace 或 V2 外部分享會讀 `/api/org`，外部分享需要 `/api/datasources`，Classic 另按需取 library element。分享檔在 `share/`，不加入備份索引。Rust 依官方行為實作，未引入前端依賴。Classic 復用原有 prompt 轉換，輸入名稱及 plugin 描述可能與前端不同。V2 同類資料來源的編號受遍歷順序影響。單張分享不提供 YAML，V2 外部分享只支援目前組織推導的 namespace，遇 LibraryPanel 明確拒絕。檔案仍含查詢、常數和顯示名稱，不能當成匿名資料。

資源路徑為 GET `/apis/{group}/{version}/namespaces/{ns}/{plural}` 和其下的 `/{metadata.name}`。variables 用 `dashboard.grafana.app/v2/variables`，其餘用 `rules.alerting.grafana.app/v1beta1` 的 `alertrules`、`recordingrules`、`rulesequences`。後三者須明示版本。識別資料只保留 apiVersion、kind、名稱、namespace、UID、resourceVersion 和 folder 註解。整批讀完才輸出，上限一萬頁。12 系列的 404 是實測結果，指定版本不自動降級。

### 具體回歸與修正

| 嚴重度 | 重現 | 改動與驗證 |
|---|---|---|
| 高 | Classic 的 Prod-East、Prod East、Prod East 2 產生兩個相同的 DS_PROD_EAST_2 | 共享命名函式保留所有已用尾碼，雙向排列驗證資料來源和常數各 3 個不同名稱。原 prompt 路徑同時修正撞名。 |
| 高 | Classic 外部檔帶出查詢上次的選值及未使用的資料來源 UID | 重現後限定單張分享清理選值、選項，refresh 0 改 1，保留指向真實輸入的變數。 |
| 高 | V2 Adhoc 與 GroupBy 變數在根層有 datasource，初版讀成 spec，測試得到 null | 按官方欄位重映射，涵蓋巢狀 tab、row、重複 UID、變數、註解和跨面板查詢。 |
| 中 | 單張 Classic 與已指定 namespace 的本地 v2 會多查 org | 移除不必要的 GET，拒絕跨 namespace 解析外部資料來源，fixture 斷言路徑。 |

### 變更及可重跑的檢查

- Rust 的 `commands/resource/{catalog,cli_defs,runtime,render,metadata_rust_tests}.rs`、`grafana/api/app_platform.rs`、`commands/dashboard/export_share*.rs`、`export_prompt/{inputs,variables}.rs`、export、scope、CLI 定義、說明、解析測試及建立 ExportArgs 的呼叫端。CI 在 `.github/workflows/ci.yml`、`scripts/check-grafana-release.jq`、`scripts/test-rust-live-grafana.sh`。更新 command-surface、雙語 dashboard-export、resource、resource-get、resource-list、維護文件及產生檔。
- `cd rust && cargo build --locked --bin grafana-util`、`cargo test --lib sharing_` 和專案根目錄的 `make quality-rust` 通過。2166 個 Rust 測試通過，依原設定忽略 1 個 Keychain 手動測試。fmt、Clippy 通過。前一輪 Python 結果見上份報告，本輪沒有改動 Python。
- `make man html`、`make -k quality-docs-surface quality-ai-workflow man-check html-check quality-architecture quality-output-contracts`、`bash -n scripts/test-rust-live-grafana.sh`、`git diff --check` 通過。架構有 5 個檔案長度警告。jq 以官方最近 100 筆 release 與合成 draft、預發行、security 修訂及舊 pin 比對，提醒不改版，未觸發遠端 CI。
- 依序 `bash "$U/matrix.sh" rust:13.4.1 rust:12.4.18 rust:12.0.10`。每次啟動一個獨立容器，明確比對 health 版本，驗收 dry-run、覆寫拒絕、重跑、來源不變及預期 404。另以 `python3 "$R/round.py" 12.0.0 13.4.1` 產出合成測例。以 `python3 "$R/resources.py"` 在 13.4.1 建立一次性資料，四種資源各 list、get 乘以 text、JSON、table、YAML 共 32 組通過。確認 folder、region--labfolder、無 spec 和合成敏感值。建資料使用 Lab API，CLI 只做讀取。
- `node "$R/official.mjs"` 使用 13.4.1 官方轉換函式和模擬的 datasource 清單。12.0.0、13.4.1 Classic 皆辨識一個選項並換掉 panel 和 target 的 UID。13.4.1 的單來源 V2 spec 與 makeExportableV2 結構相等，extractV2Inputs 和 applyV2Inputs 能換成新 UID 且移除匯出標籤。未驗證瀏覽器、完整前端或各種外掛。
- 短效 HTTP fixture 透過 `python3 "$R/single.py"`、`python3 "$R/single.py" classic` 和 `python3 "$R/negative.py"` 直接執行二進位。驗證第二頁 401、403、404、500、異常 JSON 均退出 1 且無部分清單，單張錯版、錯 UID、權限不足、LibraryPanel 和 namespace 不符均不落檔。

R 為 `/tmp/codex/grafana-utils/check/20261226T060147Z-phase2`，U 為 `/tmp/codex/grafana-utils/check/20261226T052224Z-upstream`。保留來源、合成樣本、短效腳本與 logs，系統可能清理。重跑需匯出 R、U，重建 R/tmp 並指定 TMPDIR 和 CARGO_TARGET_DIR 為 R/tmp 和 R/target。
