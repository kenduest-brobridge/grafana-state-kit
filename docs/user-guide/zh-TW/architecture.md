# 系統架構與設計原則

## 適用對象

需要備份 Grafana、跨環境或跨組織搬移面板與資料來源，或想確認 Classic `raw/` 與原生 `resource-v2/` API 選擇規則的工程師。

## 主要目標

選對匯出格式、正確保留資料夾與資料來源對應，並在執行前分清楚哪些命令會寫入 Grafana。日常作業可直接透過 [config profile](../../commands/zh-TW/profile.md) 或連線憑證執行；[workspace](../../commands/zh-TW/workspace.md) 留到跨資源批次套用時再選用。

## 採用前後對照

寫入前先記下來源 UID、資料夾、組織與固定資料來源 UID，並執行 `grafana-util --version` 與 `grafana-util dashboard import --help`（已發布的 **v0.14.0** 預覽務必加 `--dry-run`；尚未發布的 **v0.15.0** 分支在匯入與還原時預設預覽）。寫入後比對備份，或重跑相同預覽確認顯示 `no_change`。

## 哪些操作會寫入

下表規則適用於尚未發布的 **v0.15.0** 分支（使用 **v0.14.0** 時，預覽一律加 `--dry-run`）。並非所有指令都會預設預覽或建立備份；寫入前請先核對各指令參考頁。

| 工作 | 命令 | 影響與寫入行為 |
| :--- | :--- | :--- |
| 檢查與查看狀態 | [`config profile`](../../commands/zh-TW/profile.md) `validate --live`、[`status`](../../commands/zh-TW/status.md) `capabilities`、`live`、`staged` | 僅唯讀（`/api/health`、`limit=1` API 探測、讀取線上或本機狀態），不代表具寫入權限。 |
| 匯出與比對 | [`dashboard export`](../../commands/zh-TW/dashboard-export.md)、[`dashboard diff`](../../commands/zh-TW/dashboard-diff.md) | `export` 只寫本機檔案。`diff` 僅唯讀（回傳狀態 `0` 一致、`1` 有差異或缺少、`2` 錯誤）。 |
| 匯入面板 | [`dashboard import`](../../commands/zh-TW/dashboard-import.md) | 預設預覽；`--yes` 只建立缺少的面板。`--overwrite` 會直接寫入（預覽請加 `--overwrite --dry-run`）。 |
| 還原面板 | [`dashboard restore`](../../commands/zh-TW/dashboard-restore.md)、[`dashboard history`](../../commands/zh-TW/dashboard-history.md) | 本機備份 `restore` 只更新既有面板並略過缺少的 UID（補回已刪除面板請另用 `dashboard import --missing-only`）。線上 `history restore` 會把舊版複製成**新的最新版本**，原歷史版本仍保留。 |
| 其他資源與批次 | [`datasource import`](../../commands/zh-TW/datasource-import.md)、[`alert import`](../../commands/zh-TW/alert-import.md)、[`alert restore`](../../commands/zh-TW/alert-restore.md)、[`access`](../../commands/zh-TW/access.md)、[`workspace`](../../commands/zh-TW/workspace.md) | 資源匯入預設預覽；`--overwrite` 直接寫入（告警覆寫與還原另須 `--if-match`）。`workspace apply --live` 會寫入已儲存計畫。 |

當 `dashboard import` 取代既有面板時（包含 `dashboard restore`），工具會先把符合的線上面板備份到輸入路徑旁的私人 `before-*` 目錄（或 `--backup-dir NEW`），並於第一筆寫入前逐檔讀回驗證。預覽不會建立備份；其他指令的復原機制請見各指令參考頁。

## 如何選擇匯出檔案

- **Classic 備份（`raw/`、`index.json`、`folders.json`）**：請完整保留，資料夾路徑記在面板 JSON 之外。從非空資料夾清單新增 Classic 面板時加 `--ensure-folders`（或用 `--import-folder-uid` 指定單一目標）。權限另外保存為稽核紀錄，匯入與還原皆不會套用權限。
- **分享與檔案佈建**：`prompt/` 供 Grafana 網頁上傳，`share/`（`--share-externally`）供單張面板分享，`provisioning/` 供 Grafana 檔案佈建。命令列匯入會拒絕 `prompt/` 與未解析的外部標記。
- **資料來源對應與機密**：`--map-datasource OLD=NEW` 在 `dashboard diff` 與 `dashboard import`（Classic 或 v2）中於記憶體替換固定 UID 一次，查詢文字、變數（`$ds`、`[[ds]]`、`${source}`）與原始備份不變（不可搭配 `--use-export-org`）。資料來源 `datasources.json` 會遮蔽機密，缺少的值請於 [datasource import](../../commands/zh-TW/datasource-import.md) 另行提供。
- **原生格式**。`--native` 會匯出伺服器支援的穩定格式。`resource-v1/` 供封存，`resource-v2/` 可用於原生匯入。
- **混合備份**。自動模式下，指定 `--ensure-folders` 等 Classic 專用參數會選用 `raw/`。否則，若備份中有 v2 檔案，工具會先探測目標的 v2 集合。若來源包含多個命名空間，請用 `--resource-namespace` 指定目標。詳見[匯入格式選擇](../../commands/zh-TW/dashboard-import.md)。
- **嚴格 `404` 降級邊界**：**僅當該集合探測回傳 HTTP `404`**，才改用合併備份中的 Classic `raw` 副本（`fallback=used`）。`401`/`403`、`5xx`、網路或格式錯誤會立即停止；僅含 v2 的輸入、明確指定 `--input-format resource-v2` 與 `dashboard restore --resource-namespace` 絕不降級。完整範例見 [dashboard import](../../commands/zh-TW/dashboard-import.md) 與 [dashboard diff](../../commands/zh-TW/dashboard-diff.md)。

```bash
# 選擇格式前，先探測 Classic、v1 與 v2 面板清單 API 是否可用。
grafana-util status capabilities --profile prod --namespace default --output-format json
# 用 v0.15.0 預覽混合備份的覆寫結果，將預覽檔存放在備份目錄之外。
grafana-util dashboard import ./dashboards --profile stage --overwrite --dry-run --backup-dir ./before --json > preview.json
```

## 成功判準

- 寫入前，標準錯誤輸出的 `selected=` 與預期的 Classic 或 `resource-v2` 格式一致。
- 目標 UID、資料夾、組織與資料來源皆符合預期；重跑預覽顯示 `no_change`（`dashboard diff --ignore-version` 回傳狀態 `0`）。

## 失敗時先檢查

- **預覽無法鎖定版本**：預覽不會鎖定目標修訂版，也不能證明具有寫入權限。請把 JSON 預覽存在輸入目錄外，並以 `--if-match @preview.json` 防止期間異動。
- **範圍與託管權屬**：重試前核對組織（`/api/org`）、資料夾 UID 與路徑、外掛、元件庫面板與固定資料來源 UID。由 Git Sync 或檔案佈建管理的目標應改回原始來源。
- **寫入中斷與敏感資料**：批次寫入不會自動回滾；請核對標準錯誤輸出的筆數摘要、線上現況與 `before-*` 備份後再決定重試或還原。分享匯出檔前仍須檢查查詢、網址與標籤。

---
[⬅️ 上一章：自動化與 CI](role-automation-ci.md) | [🏠 回首頁](index.md) | [➡️ 下一章：Dashboard 管理](dashboard.md)
