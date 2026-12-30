# datasource import

匯入預設只預覽。使用 `--yes` 寫入時會保護既有項目。`--overwrite` 會直接寫入，包含更新既有項目。若只想預覽覆寫結果，請用 `--overwrite --dry-run`。

即使 `datasource diff` 顯示內容相同，使用 `--overwrite` 仍可能增加 Grafana 資料來源版本。設定一致且不需輪替密碼時，可略過更新。匯出檔無法核對機密值。

批次寫入中斷時，標準錯誤會列出已收到成功回應的項目、停止位置及後續未嘗試數量。先讀回停止的那筆，再決定是否重試。
計數只涵蓋該組織的預定寫入。

目錄可直接指定，也可沿用 `--input-dir`。兩種寫法只能選一種。

```bash
# 將覆寫預覽存到輸入目錄外。
grafana-util datasource import ./datasources --profile dev --overwrite --dry-run --json > preview.json
```

## 覆寫與回復

匯出時，`--overwrite` 只取代本機檔案。匯入時，它會直接寫入 Grafana。更新前，CLI 會將符合的既有資料來源設定備份到輸入目錄旁的私人目錄 `before-*`。可用 `--backup-dir NEW` 指定輸入目錄外尚未存在的目錄。

如需核對預覽後是否有變動，請先檢查 `preview.json`，寫入時再用 `--if-match` 讀取頂層的 `ifMatch`。這項選用檢查不涵蓋機密值，也不能搭配 `--create-missing-orgs`。

```bash
# 核對後寫入，並指定新的備份目錄。
grafana-util datasource import ./datasources --profile dev --overwrite --if-match @preview.json --backup-dir ./before
```

回復時，請在同一目標以清單格式匯入備份根目錄，沿用原本的組織選擇。若備份是依匯出組織分別保存，請保留 `--use-export-org`。寫入前先另存新的預覽。

```bash
# 儲存資料來源的還原預覽。
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > recovery.json
```

核對後，保留 `--overwrite`，將 `--dry-run --json > recovery.json` 換成 `--if-match @recovery.json` 寫入。回復不會刪除先前新增的資料來源。若備份中的目標已不存在，或原伺服器、組織或資料來源身分不符，回復會停止。

備份不含密碼或 token。用備份更新時，若未另行提供新值，會保留目標目前的機密值。若匯入一般匯出檔且檔案含有占位符，仍須另外提供所有必要的機密值。

## 用途
用 Grafana API 匯入 datasource inventory。

## 何時使用
當您有本地 dataworkspace package 或 provisioning 樹，想把它推進 Grafana，無論是實際執行或 dry run，都可以使用這個指令。

## 安全復原資料來源備份

先比對備份與 Grafana，再將備份重新匯入原目標。合併匯出時，兩次匯入都要保留 `--use-export-org`。選用的 `--if-match` 不可與 `--create-missing-orgs` 併用。若目標或識別資料不符，復原會中止。現有密碼會保留，先前新增的資料來源也會留下。

```bash
# 儲存資料來源的還原預覽。
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > recovery.json
# 先核對預覽再寫入。
grafana-util datasource import ./before --profile dev --overwrite --if-match @recovery.json
```

## 重點旗標
- `--input-dir`：inventory 或 provisioning 輸入的來源路徑。
- `--input-format`：選擇 `inventory` 或 `provisioning`。
- `--org-id`、`--use-export-org`、`--only-org-id`、`--create-missing-orgs` 控制跨組織匯入。建立缺少的組織時，即使已指定 `--overwrite`，仍須加上 `--yes`。
- `--overwrite`、`--update-existing-only`、`--require-matching-export-org`、`--backup-dir NEW`、`--if-match @preview.json` 控制匯入和回復。
- `--secret-values`：在匯入時解析佔位秘密值。
- `--secret-values-file`：從 JSON 檔提供佔位秘密值，供匯入時解析。
- `--dry-run`、`--table`、`--json`、`--output-format`、`--no-header`、`--output-columns`、`--list-columns`、`--progress`、`--verbose`：預覽與回報控制。若要用唯讀終端機 review，可用 `--output-format interactive`；若想看完整 dry-run 表格欄位，可用 `--output-columns all`。
- dry-run 輸出可包含 `target_uid`、`target_version`、`target_read_only` 與 `blocked_reason`，讓 read-only 或 provisioned target 在 live import 前就可見。

## 範例
```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --profile prod --input-dir ./datasources --table
```

```bash
# live import 前先用互動式畫面 review datasource actions。
grafana-util datasource import --profile prod --input-dir ./datasources --output-format interactive
```

```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --profile admin --input-dir ./datasources --use-export-org --only-org-id 2 --create-missing-orgs --json
```

```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --input-dir ./datasources --table
```

## 採用前後對照

- **採用前**：匯入 dataworkspace package 時，常常要先手動整理檔案、org 與 secrets，然後才敢碰 Grafana。
- **採用後**：一個匯入指令就能先預覽計畫、整理 org 路由，再用適當的保護機制推進 bundle。

## 成功判準

- 匯入預覽會清楚顯示哪些 org 與 datasource 會被修改
- interactive dry-run output 可讓 operator 檢查每個 action、blocker、warning 與 review hint，且不揭露 secret values
- update 會使用 target datasource UID，並顯示 target version/read-only evidence
- provisioning 與 inventory 兩種輸入都能正確路由
- secrets 在 live import 前就已經解開，不會等到送出後才發現問題

## 失敗時先檢查

- 如果匯入碰到錯的 org，先確認路由旗標再重跑
- 如果計畫看起來不完整，先確認 `--input-format` 與 bundle 是 inventory 還是 provisioning
- 如果 dry-run 回報 `blocked-read-only`，target datasource 很可能由 Grafana provisioning 管理，應回到來源設定修改
- 如果 secrets 還沒解開，先檢查 `secureJsonDataPlaceholders` 裡的 placeholder 名稱，以及 `--secret-values` 或 `--secret-values-file` 提供的 key 是否對得上

## 相關指令
- [datasource list](./datasource-list.md)
- [datasource export](./datasource-export.md)
- [datasource diff](./datasource-diff.md)
