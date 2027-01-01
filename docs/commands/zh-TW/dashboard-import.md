# dashboard import

先確認安裝版本。v0.14.0 預覽時務必加上 `--dry-run`。以下範例使用新版 CLI。

匯入預設只預覽。只新增時加上 `--yes`。**`--overwrite` 會直接新增或更新面板，無須 `--yes`。** 若要預覽覆寫，請用 `--overwrite --dry-run`。

要從備份復原現有面板，請看 [dashboard restore](./dashboard-restore.md)。

若只要補回缺少的面板，先用 `grafana-util dashboard import ./before --profile dev --missing-only` 預覽，核對後再加 `--yes`。既有 UID 會略過。Classic 需提供 UID，原生 v2 需提供 `metadata.name`。請使用既有組織，並移除覆寫、互動及資料夾路徑比對選項。

## 匯入面板

標準錯誤輸出的 `selected=` 顯示實際使用格式。若 Classic 預覽提示新面板會放入 General，請加上 `--ensure-folders` 再預覽，以便在寫入前核對原有資料夾結構。此操作需要非空的資料夾清單。若 `folders.json` 是空陣列，且預計放入 General，請省略 `--ensure-folders`。混合備份搭配 `--ensure-folders` 時，比對和匯入都指定 `--input-format raw`。

用 `grafana-util dashboard import ./dashboards --profile dev` 預覽，完整選項請看 `grafana-util dashboard import --help-full`。備份完成後，標準錯誤輸出會列出還原預覽指令。執行時請沿用原本的 profile 與組織。

只搬一張面板時，可指定含 UID 的 Classic JSON 或具有名稱的原生 v2 Dashboard。相鄰檔案不會一併匯入。外部分享檔的資料來源佔位符請先在 Grafana 解析。

```bash
# 預覽匯入單一 Classic 面板。
grafana-util dashboard import ./one/share/cpu.classic.json --profile dev
# 選取要覆寫的面板並確認變更。
grafana-util dashboard import ./dashboards --profile dev --overwrite --interactive --backup-dir ./before
```

在終端機核對要更新的面板。取消時不寫入 Grafana，也不建立備份。Classic 請逐一檢視選取項目再按 Enter，v2 用方向鍵移動、空白鍵勾選，按 Enter 後用 `y` 確認。只備份和寫入選取的面板。分次執行的 `--if-match` 限非互動匯入。

多組織使用 Basic auth，先執行 `grafana-util dashboard import ./all --profile admin --use-export-org --update-existing-only --backup-dir ./before`。加上 `--yes` 後會先把所有符合的既有面板存到 `before/orgs/org_<id>/raw/`，完成後才開始寫入。此 Classic 流程限既有組織，不可搭配 `--create-missing-orgs` 或 `--interactive`。寫入中斷時，前面的組織可能已更新。請在同一站台用 `grafana-util dashboard import ./before/orgs --profile admin --use-export-org --update-existing-only` 預覽還原，先確認有無後續編輯。

多組織備份可用 `grafana-util dashboard import ./backup --use-export-org` 預覽。空組織會跳過，保留目標既有面板，即使指定 `--create-missing-orgs` 也不會為零筆資料建立組織。原生 v2 空備份請保留根目錄或完整的 `resource-v2/`，並選擇提供 v2 的目標。原生 v1 僅供封存。單獨的空目錄無法作為備份。

匯入合併備份時，自動偵測會檢查索引中每種面板格式是否完整，每張面板各有一份檔案。明確指定 `--input-format resource-v2` 時只檢查 v2。若有缺檔、路徑重複或 UID 不符，請先補回原始檔案。若只想還原部分面板，可將所需的面板檔案放到獨立目錄，先預覽再匯入。

舊備份若有 `raw/history/index.json` 這類檔案，匯入會依內容辨識面板。若 Classic 回報 `meta.folderUid` 格式錯誤或資料夾索引中的面板 UID 重複，請核對原始備份再重試。原生 v2 的 labels 和 annotations 若有值，必須是 JSON 物件。

Classic 預覽與匯入會比對目標外掛清單，包含折疊列裡的面板。列本身不需要外掛。原生 v2 新增或更新時，若缺少 ID 結尾為 `-panel` 的視覺化外掛，或無法讀取外掛清單，會在標準錯誤輸出警示，仍可繼續匯入。其他自訂外掛請另外確認。

Classic 預覽會彙整多張 Dashboard 可獨立檢查的相依問題。遇到權限、連線或回應格式錯誤時會停止。請修正後重新預覽。

預覽需要讀取權限。實際寫入時 Grafana 才會檢查寫入權限。Classic 更新使用本次命令讀到的目標版本。遇到衝突時，請先核對最新內容再重試。

Classic 預設只新增。寫入時會移除備份中的面板版本號，避免版本相同時誤更新既有 UID。確定要更新既有面板才加 `--overwrite`。

互動匯入會在寫入前重新檢查目標。Classic 或原生 v2 若要分兩次執行，先用 `grafana-util dashboard import ./backup --profile dev --overwrite --dry-run` 預覽。若有待寫入變更且沒有阻擋項目，標準錯誤輸出會列出含 `--if-match` 的 POSIX shell 指令。核對目的地及自訂的備份路徑後，在原目錄執行。指令省略網址和憑證，請透過 profile 或環境變數沿用原連線。請勿自動執行標準錯誤輸出的內容。

請將 JSON 預覽存到輸入目錄外。選用的 `--if-match @preview.json` 會讀取頂層 `ifMatch`，也可直接傳入標準錯誤輸出列出的 SHA-256 指紋。也可搭配 `--update-existing-only`。Classic 搭配 `--use-export-org` 時，所有選取的既有組織共用一個頂層指紋。寫入時沿用相同的組織參數。`--if-match` 不可搭配 `--interactive` 或 `--create-missing-orgs`。使用 `--org-id` 或依匯出組織分流時，CLI 會在存取該組織的面板前，透過 `/api/org` 核對實際組織。不符時會停止操作。

加上指紋後，若輸入、選用格式、目的地或面板版本改變，匯入會在第一筆寫入前停止。請重新預覽並核對差異。省略 `--if-match` 時沿用匯入當下的目標狀態。兩種方式都不會鎖住整批面板。


Classic 或原生 v2 匯入會在覆寫前，於輸入路徑旁自動建立獨立的 `before-*` 備份目錄。若輸入位於含 `export-metadata.json` 或 `index.json` 的匯出目錄內，備份會放在該匯出目錄旁。若要自訂路徑，可搭配 `--overwrite` 或 `--update-existing-only` 使用 `--backup-dir "$HOME/dashboards-before"`。請在專案和輸入目錄外指定新目錄，父目錄須已存在。預覽只檢查路徑。正式匯入會先保存對應的既有面板。CLI 會逐檔讀回比對。在 Unix 上，備份根目錄和檔案只開放給擁有者。備份失敗即停止，沒有既有面板就不建立目錄。請保留備份直到確認復原完成，CLI 不會自動刪除。

在相同目的端執行 `grafana-util dashboard import ./before --update-existing-only` 預覽還原。先核對是否有後續編輯，再取出需要還原的檔案重新預覽，使用該次指紋還原。Classic 預設保留目前的資料夾，若要移回原處可指定 `--import-folder-uid`。還原不會刪除新建的面板、還原權限或重建資料夾。

CLI 回報批次寫入失敗時，標準錯誤會列出已收到成功回應的項目、停止位置及後續未嘗試數量。若連線中斷，Grafana 可能已寫入，但 CLI 沒收到成功回應。強制中止時可能沒有摘要。請先核對備份和線上狀態，再決定是否重試或還原。

若備份的上層目錄唯讀，請使用 `--backup-dir`，在輸入範圍外可寫入的目錄指定新路徑。CLI 不會自行改存其他地方。部分寫入後，請在相同目標執行提示的唯讀指令，再單獨比對備份。
Classic 可用 `dashboard history restore` 還原單張面板。先確認版本即可預覽。

Classic 和原生 v2 匯入會先檢查引用的 Library Panel。缺少時請先在目標還原，權限不足則表示無法查證。匯入面板不會建立 Library Panel 或 Alert 規則。

原生 v2 新增及更新時，預覽與匯入都會核對 DataQuery 的固定資料來源 UID 和類型。請使用目前組織與目標 namespace 相符的 profile。`${source}` 等變數引用會保留，搬移後請確認目標環境的變數選項。

目錄可直接指定，也可沿用 `--input-dir`。兩種寫法只能選一種。

```bash
# 預覽匯入 dev 的面板。
grafana-util dashboard import ./dashboards --profile dev --output-format json
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。

目標缺少資料來源 UID 時，工具會依匯出清單比對名稱與類型，找到唯一候選才提示。確認目標後，用 `--map-datasource OLD=NEW` 指定對應，多組可重複指定。這會在記憶體中替換 Classic 的固定資料來源 UID 或原生 v2 DataQuery 引用，每個引用只替換一次。查詢文字、名稱、`$ds` 和 `[[ds]]` 等變數與備份原檔都保持不變。正式匯入也要帶相同對應。單一組織可加 `--interactive`。Classic 需逐一檢視所選面板，每組對應都要在選取範圍內用到。原生 v2 選取的面板也須涵蓋每組對應。不可搭配 `--use-export-org`。

```bash
# 預覽 stage 的固定資料來源 UID 對應。
grafana-util dashboard import ./dashboards --profile stage --map-datasource prom-dev=prom-stage --interactive
```

匯入後用相同對應加上 `--overwrite --dry-run` 再預覽一次，確認是否為 `no_change`。Classic 和原生 v2 面板也可在 `dashboard diff` 帶入相同的 `--map-datasource OLD=NEW` 檢查剩餘差異。同批選取的 Classic 檔案不能重複使用相同的非空 Dashboard UID。

Classic 使用 `--overwrite` 或 `--update-existing-only` 更新時，若內容與資料夾相同，會顯示 `no_change` 並略過寫入。備份的數字 ID 和版本號不同不會觸發更新。

從 raw 匯出新增面板時，加上 `--ensure-folders` 可依 `index.json` 和 `folders.json` 還原資料夾。省略此選項時，沒有資料夾資訊的面板可能落在 General。明確指定的 `--import-folder-uid` 優先。可在 JSON 預覽中比較 `sourceFolderPath` 和 `folderPath`。

索引指定的資料夾或父層與目標衝突時，請核對 UID 與路徑再重試。搬移時保留完整目錄結構。若索引能辨認原目錄，raw 與 provisioning 的相對路徑可隨匯出目錄改名。指向輸入目錄之外的絕對路徑會被拒絕。


## 用途
透過對應的 Grafana API 匯入 classic dashboard JSON 或原生 dashboard schema v2 resource JSON。

## 何時使用
當您手上有屬於 Grafana API 狀態管理的本地匯出樹，想把儀表板推回 Grafana，無論是實際執行或 dry run，都可以使用這個指令。預設 `--input-format auto` 會先辨識匯出 lane，再選擇對應 API。Classic 匯入使用 `raw/` 或 `provisioning/`；當精確的 v2 collection endpoint 存在時，會使用 `resource-v2/` JSON resource。不會讀取 Grafana UI 的 `prompt/` lane。

不要用這個指令繞過來源管理。如果目標 dashboard 是 Grafana Git Sync 或 file provisioning 管理，應該修改 Git repository、PR 或 provisioning source，再由該流程部署，而不是強制走 dashboard API 匯入。

## 採用前後對照
- **採用前**：匯入比較像盲目 replay，folder、org 或 schema 問題往往要打到 live 後才知道。
- **採用後**：用 `--overwrite --dry-run` 核對變更，移除 `--dry-run` 即寫入。

## 復原儀表板覆寫

先比對備份與線上面板。使用 `--ignore-version` 可忽略版本號差異。`restore` 只更新仍存在的面板，略過找不到的 UID。先確認覆寫後有沒有人修改面板，再用選用的指紋保護這次還原。若還需要補回已刪除的面板，才執行以下命令，並在寫入前核對缺少的 UID。

```bash
# 預覽哪些面板需要補回。
grafana-util dashboard import ./before --profile dev --missing-only
# 先核對預覽再寫入。
grafana-util dashboard import ./before --profile dev --missing-only --yes
```

## 重點旗標
- `--input-dir`：classic lane、匯出的 `resource-v2/` 目錄或合併匯出根目錄。
- `--input-format`：預設為 `auto`；也可以選擇 `raw`、`provisioning`，或明確指定原生 resource lane `resource-v2` 以略過自動判斷。
- `--resource-namespace`：`resource-v2` 匯入使用的最終 App Platform destination namespace。Auto mode 會推斷單一來源 namespace，只有來源文件省略時才使用 `default`；傳入此旗標可覆寫推斷結果。明確指定 `--input-format resource-v2` 且省略此旗標時則使用 `default`。
- `--local`、`--run`、`--run-id`：不傳 `--input-dir`，改從 artifact workspace 的 dashboard lane 讀取來源。
- `--org-id`、`--use-export-org`、`--only-org-id`、`--create-missing-orgs` 控制跨組織匯入。建立缺少的組織時，即使已指定 `--overwrite`，仍須加上 `--yes`。
- `--import-folder-uid`：強制指定目的資料夾 UID。
- `--ensure-folders`、`--overwrite`、`--update-existing-only`：控制匯入行為。
- `--require-matching-folder-path`、`--require-matching-export-org`、`--strict-schema`、`--target-schema-version`：安全檢查。
- `--import-message`：儲存在 Grafana 的修訂訊息。
- `--interactive`、`--dry-run`、`--table`、`--json`、`--output-format`、`--output-columns`、`--list-columns`、`--no-header`、`--progress`、`--verbose`：預覽與回報控制。若想看完整 dry-run 表格欄位，可用 `--output-columns all`。

## 自動選擇輸入 lane

使用預設的 `--input-format auto` 時，匯入器會在任何 mutation 前先盤點指定目錄。若合併匯出同時含有 Classic raw 與 resource-v2，會先對
`/apis/dashboard.grafana.app/v2/namespaces/<namespace>/dashboards?limit=1`
執行有界線的 `DashboardList` 探測；只有真正的 `404` 才能退回同一個匯出根目錄內的 Classic raw。驗證或授權錯誤、格式錯誤的成功回應與 server error 都會保留為錯誤。只有 resource-v2 的輸入不會轉換成 Classic。路由決策會寫到 stderr，因此 JSON dry-run 的 stdout 仍保持合法 JSON。

來源文件若只有一個非空 namespace，auto mode 會沿用它；若 namespace 衝突，請傳入 `--resource-namespace`。文件都沒有 namespace 時才使用 `default`。Classic-only 路由旗標會讓合併匯出留在 raw lane，且不探測 resource-v2。

## 成功判準
- dry-run 先把 create/update 動作列清楚，再進入 live replay
- dry-run 也會顯示目標 UID 的 live dashboard ownership evidence，包含 provisioned 或 managed-state 警告
- 目的 org 與 folder 路由足夠明確，可以先 review
- 這次匯入使用的是正確的輸入 lane：`raw`、`provisioning` 或 `resource-v2`，不是 `prompt`；auto mode 會在 stderr 顯示選擇結果
- Git Sync 或 file-provisioned targets 會被視為 source-owned，應回到 repository 或 provisioning workflow 處理

## 原生 resource-v2 安全邊界

`--input-format resource-v2` 只接受 JSON resource，且必須包含 `apiVersion: dashboard.grafana.app/v2`、`kind: Dashboard`、穩定且非空的 `metadata.name`，以及 object 型態的 `spec`。此 lane 會保留 v2 schema，不會轉換成 classic dashboard JSON。

指定 `--input-format resource-v2` 時，若集合探測 `/apis/dashboard.grafana.app/v2/namespaces/<namespace>/dashboards?limit=1` 回傳 `404`，匯入會停止，不會改用 `/api/dashboards/db`。集合探測成功後，若讀取單張儀表板時收到 `404`，匯入工具會將該儀表板列為待建立項目。若指定 `--update-existing-only`，則會略過該項目。身分驗證或授權失敗時，匯入會停止。

Resource-v2 匯入僅支援單一 namespace，不能搭配以下 classic 路由與驗證旗標：`--org-id`、`--use-export-org`、`--only-org-id`、`--create-missing-orgs`、`--require-matching-export-org`、`--require-matching-folder-path`、`--ensure-folders`、`--strict-schema`、`--target-schema-version`。

用 `--dry-run` 可先檢查 create、update、no-change、skip 或 blocked 動作。`--overwrite` 可新增或更新資源。`--update-existing-only` 只更新既有資源，略過不存在的項目。若 Grafana 回報 Git Sync 或 file provisioning ownership，直接更新仍會被阻擋，也沒有繞過 ownership 的旗標。Resource 匯入不會刪除、prune 或 rollback dashboard。

Resource-v2 dry-run 的 text、table 與 JSON 都會顯示來源路徑、API version、namespace、resource name、folder、ownership、blocker 與 changed fields。Table 的 `--output-columns` 可使用 `api_version`、`namespace`、`name`、`source_path`、`action`、`folder`、`ownership`、`blocker` 與 `changed_fields`。使用具 TUI 功能的 build 執行 `--interactive` 時，可搜尋並捲動檢查相同證據；只有明確確認後才會寫入 create/update resource。Interactive mode 需要 stdin 與 stdout 都是 TTY。

JSON dry-run 會輸出單一版本化文件，包含 `kind`、`mode`、`dashboards` 與 action `summary`。Combined-root index path 與 standalone discovery 都不得離開選定的 input root，並會拒絕 symbolic link。比較時會正規化 Grafana 自動補入的 v2 schema default，因此相同來源重跑會回報 `no_change`，不會誤判為 update。

Resource-v2 live apply 會依序執行，第一個 write 失敗時立即停止。錯誤會列出 completed、failed、not-attempted resource identity，保留原始 HTTP status，並明確說明未嘗試 rollback。

## 失敗時先檢查
- 如果 folder 或 org 落點不對，先檢查路由旗標，不要直接重跑 live import
- 如果看起來會刪或覆蓋太多，先停在 `--dry-run` 並回頭檢查匯出樹
- 如果 Grafana 回報目標 UID 是 provisioned 或 Git Sync-managed dashboard，不要改用直接 import 重試；請更新它的來源並沿原本 lane 重新部署
- 如果 schema 被擋下來，先確認來源資料是不是需要先正規化再匯入
- 如果 resource-v2 回報 API 不可用，請確認 Grafana 有提供 v2 `/apis` endpoint；不要改用 classic 匯入重試同一份 resource
- 如果 resource-v2 選到錯誤 namespace，請明確傳入 `--resource-namespace` 並重新檢查 dry-run；來源的 `metadata.namespace` 不具有最終權威

## 範例
```bash
# 預覽更新並核對 preview.json，再執行下一步。
grafana-util dashboard import ./dashboards --profile dev --overwrite --dry-run --backup-dir ./before --json > preview.json
```

```bash
# 僅在指紋仍符合時寫入。
grafana-util dashboard import ./dashboards --profile dev --overwrite --backup-dir ./before --if-match @preview.json
```

```bash
# 用 Grafana API 匯入儀表板 JSON 檔案。
grafana-util dashboard import ./dashboards/raw --profile dev --table
```

```bash
# 從最新的 profile artifact workspace dashboard run 做 dry-run import。
grafana-util dashboard import --profile prod --local --table
```

```bash
# 讓 importer 在 Grafana 12+/13 提供 v2 collection endpoint 時自動選擇 resource-v2。
grafana-util dashboard import ./dashboards --profile prod --table
```

```bash
# 預覽將覆寫的面板。
grafana-util dashboard import ./dashboards --profile prod --overwrite --dry-run
```

```bash
# 不使用 auto，明確指定 expert lane。
grafana-util dashboard import ./dashboards/resource-v2 --profile prod --input-format resource-v2 --resource-namespace default --table
```

## 相關指令
- [dashboard export](./dashboard-export.md)
- [dashboard convert raw-to-prompt](./dashboard-convert-raw-to-prompt.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard publish](./dashboard-publish.md)
