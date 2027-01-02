# 這個工具是做什麼的

`grafana-util` 是用來備份、比對、搬移與還原 Grafana **12.0+** 資源的 Rust 命令列工具。日常作業直接使用各資源指令（`dashboard`、`datasource`、`alert`、`access`），搭配已儲存的 [config profile](../../commands/zh-TW/profile.md) 或直接帶網址與憑證即可；[workspace](../../commands/zh-TW/workspace.md) 留到跨資源批次套用時再選用。

**寫入前先確認版本。** 安裝腳本預設下載已發布的 **v0.14.0**；本分支文件說明尚未發布的 **v0.15.0** 行為。請先執行 `grafana-util --version` 與 `grafana-util dashboard import --help` 核對旗標。

## 適用對象

需要備份 Grafana、跨環境或跨組織搬移面板與資料來源、分享單張面板，或在誤覆寫後快速復原，不想手改 JSON 或反覆寫 API 腳本的工程師。

## 採用前後對照

| 工作情境 | 手動操作或臨時腳本 | 使用 `grafana-util` |
| :--- | :--- | :--- |
| 備份面板 | 逐張下載 JSON，另行記錄資料夾。 | [匯出面板](../../commands/zh-TW/dashboard-export.md)一併保存 `index.json`、`folders.json`，可加 `--include-history` 與 `--all-orgs`。 |
| 跨環境搬移面板 | 手動搜尋並修改面板 JSON 的資料來源 UID。 | 在 [dashboard diff](../../commands/zh-TW/dashboard-diff.md) 與 [dashboard import](../../commands/zh-TW/dashboard-import.md) 用 `--map-datasource OLD=NEW` 於記憶體替換固定 UID。 |
| 保留資料夾位置 | 手動重建資料夾，或讓面板落入 General。 | 保留完整 Classic 目錄，於 [dashboard import](../../commands/zh-TW/dashboard-import.md) 加 `--ensure-folders`（或 `--import-folder-uid`）。 |
| 處理資料來源機密 | 容易把機密提交進 Git 或遺漏遮蔽欄位。 | [匯出資料來源](../../commands/zh-TW/datasource-export.md)保留遮蔽佔位符；機密另由 [datasource import](../../commands/zh-TW/datasource-import.md) 提供。 |
| 復原誤覆寫面板 | 翻找舊檔並手動比對 JSON。 | `dashboard import` 取代既有面板前會先備份至 `before-*`；可用 [dashboard restore](../../commands/zh-TW/dashboard-restore.md) 預覽還原，或用 [dashboard history](../../commands/zh-TW/dashboard-history.md) 複製歷史版本為新版。 |
| 重用連線設定 | 把網址與權杖留在終端機指令紀錄。 | 用 [config profile](../../commands/zh-TW/profile.md) 存預設值（`--token-env`、`--password-env`、`encrypted-file` 或 `os`）。 |

## 常見工作與直接指令

依需求直接呼叫對應資源指令，單一資源操作不需要建立工作區。

| 領域 | 指令 | 實際用途 |
| :--- | :--- | :--- |
| 連線與檢查 | [`config profile`](../../commands/zh-TW/profile.md)、[`status`](../../commands/zh-TW/status.md)（`live`、`overview live`、`capabilities`） | 儲存連線預設、檢查 `/api/health`、查看線上狀態，或探測 Classic/v1/v2 API。 |
| 面板 | [`dashboard`](../../commands/zh-TW/dashboard.md)（`browse`、`list`、`export`、`diff`、`import`、`restore`、`history`、`dependencies`） | 備份、單張分享（`share/`）、比對、對應資料來源、從備份還原或查閱版本歷史。 |
| 資料來源 | [`datasource`](../../commands/zh-TW/datasource.md)（`list`、`types`、`export`、`diff`、`import`、`plan`、`add`、`modify`） | 盤點、匯出遮蔽後的 `datasources.json`、匯入時補齊機密，以及跨組織比對。 |
| 告警 | [`alert`](../../commands/zh-TW/alert.md)（`export`、`diff`、`import`、`restore`、`plan`、`apply`） | 匯出、比對與還原規則、聯絡點、靜音時段、範本與通知策略樹。 |
| 存取權限 | [`access`](../../commands/zh-TW/access.md)（`browse`、`user`、`team`、`org`、`service-account`） | 盤點、比對與匯入組織、使用者、團隊與服務帳號。服務帳號權杖需另行建立或刪除。 |
| 跨資源批次 | [`workspace`](../../commands/zh-TW/workspace.md)（`preview`、`apply`，選用 `scan`、`test`、`package`、`ci`） | 選用功能，需將面板、告警與資料來源合併預覽與套用時才使用。 |

## 實務操作範例

以下範例使用 v0.15.0，假設已建立 `dev` 和 `stage` 連線設定檔。預覽不會產生備份。已有覆寫前的備份時，才執行最後一行，並將 `./before` 換成實際備份路徑。

```bash
# 將 dev 環境的面板備份到新的目錄。
grafana-util dashboard export --profile dev --output-dir ./dashboards
# 套用固定資料來源 UID 對應，比對 Classic raw 備份與 stage 的差異。
grafana-util dashboard diff ./dashboards/raw --profile stage --map-datasource prom-dev=prom-stage --ignore-version
# 預覽 stage 的資料夾位置與覆寫結果。
grafana-util dashboard import ./dashboards/raw --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --overwrite --dry-run
# 從覆寫前備份預覽要還原的既有面板。
grafana-util dashboard restore ./before --profile stage
```

- **資料夾與資料來源對應**：完整保留 `raw/`、`index.json` 與 `folders.json`（新增時加 `--ensure-folders` 避免落入 General；指定單一目標用 `--import-folder-uid`）。`--map-datasource OLD=NEW` 只在記憶體替換固定 UID 一次，不改動變數（`$ds`、`[[ds]]`、`${source}`）與原始備份（不可搭配 `--use-export-org`）。
- **單張分享**：`dashboard export --dashboard-uid <UID> --model classic|v2` 輸出單檔至 `share/`；加 `--share-externally` 可讓接收者在 Grafana 介面重選資料來源。

## 預覽、寫入影響與版本差異

下表說明面板匯入與還原。其他資源的寫入條件請查閱各自的指令參考。

| 操作 | 已發布的 v0.14.0 | 本分支（預計納入 v0.15.0，尚未發布） |
| :--- | :--- | :--- |
| 預覽匯入 | 務必加上 `--dry-run` | 預設預覽 |
| 只建立缺少項目 | 省略 `--dry-run` | 預覽後加上 `--yes` |
| 預覽覆寫更新 | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| 寫入新增與更新 | `--replace-existing` | `--overwrite` 不需 `--yes` 即直接寫入 |
| 還原既有面板 | 以備份目錄預覽匯入 | `grafana-util dashboard restore ./before --profile dev`（核對後加 `--yes` 寫入） |

尚未發布的 **v0.15.0** 重點規則：

- **資源匯入加 `--overwrite` 會直接寫入**，除非同時帶 `--dry-run`。建立組織（`--create-missing-orgs`）與移除團隊成員（`access team` / `access user`）仍須 `--yes`；告警覆寫與還原另須 `--if-match @preview.json`。
- **覆寫前 `before-*` 備份與還原差異**：當 `dashboard import` 取代既有面板時（包含 `dashboard restore`），會在寫入前先把符合的線上面板備份至輸入路徑旁的私人 `before-*` 目錄（或 `--backup-dir NEW`）。本機 `dashboard restore` 只更新既有面板並略過缺少的 UID（補回已刪除面板請用 `dashboard import --missing-only`）；線上 `dashboard history restore` 則會建立新的最新版本。兩者都不會復原權限。
- **來源託管資源**：由 Git Sync 或檔案佈建管理的面板（與唯讀的佈建資料來源）會被擋下不可直接透過 API 覆寫，請改回原始來源。

## 什麼情況不需要先用這個工具

- 只是要在 Grafana 介面臨時改一個小設定或查單一數值。
- 面板由 Grafana Git Sync 或檔案佈建管理，應直接修改原始儲存庫。

## 成功判準

- 不用先建立工作區，就能直接對目標連線設定檔完成唯讀檢查、備份或比對。
- 寫入前已確認安裝版本，並依該版本的說明預覽變更。
- 覆寫前會先預覽變更、確認資料夾與資料來源處理方式，並掌握還原路徑。

## 失敗時先檢查

- 旗標行為與範例不符：先執行 `grafana-util --version` 與 `grafana-util dashboard import --help`。
- 面板或組織數量少於預期：檢查連線設定檔、目前組織範圍，以及是否需改用基本驗證（特別是 `--all-orgs`）。
- 被檔案佈建或 Git Sync 擋下：請修改原始儲存庫或佈建檔，不要重試 API 匯入。
- 需要精確語法或復原步驟：查看[疑難排解與名詞解釋](troubleshooting.md)或[指令參考](../../commands/zh-TW/index.md)。

## 下一步

- [開始使用](getting-started.md) — 安裝、建立連線設定檔與首次檢查
- [系統架構與設計原則](architecture.md) — 讀寫邊界、匯出格式與 raw/v2 選擇規則
- [新手快速入門](role-new-user.md) — 驗證模式選擇與安全起手指令
- [實戰錦囊與最佳實踐](recipes.md) — 跨環境搬移與中斷匯入的復原步驟
- [指令參考](../../commands/zh-TW/index.md) — 各指令完整旗標與範例

---
[⬅️ 回手冊首頁](index.md) | [➡️ 下一章：開始使用](getting-started.md)
