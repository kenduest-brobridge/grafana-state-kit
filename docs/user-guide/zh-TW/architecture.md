# 系統架構與設計原則

## 適用對象

需要備份 Grafana、分享單張面板或跨組織搬移資源的工程師。

## 主要目標

選擇合適的匯出格式，分清哪些命令會寫入 Grafana。日常匯出與匯入可直接指定連線設定，不必先建立 Workspace。

## 採用前後對照

搬移前記下來源 UID、資料夾與資料來源引用。匯入後比對備份，若有指定對應則重跑相同預覽。

## 哪些操作會寫入

| 工作 | 命令 | 影響範圍 |
| --- | --- | --- |
| 檢查連線 | [config profile](../../commands/zh-TW/profile.md) validate 搭配 `--live` | 呼叫健康檢查端點。資源權限須另行確認。 |
| 查看 Grafana | [status](../../commands/zh-TW/status.md) live 或 overview live | 讀取目前狀態。`status staged` 則檢查本機檔案。 |
| 搬移面板 | [dashboard](../../commands/zh-TW/dashboard.md) export、diff、import | 匯出會寫入本機。匯入預設只預覽。`--yes` 寫入時保護既有 UID，`--overwrite` 可直接覆寫。預覽覆寫請用 `--overwrite --dry-run`。 |
| 搬移其他資源 | [資料來源](datasource.md)、[告警](alert.md)、[存取管理](access.md) | 依資源選用匯入與預覽參數。獨立告警規則可以不連結面板。 |
| 批次變更 | [workspace](../../commands/zh-TW/workspace.md) preview 與 apply | 用 `--save-plan` 存下計畫，確定要寫入後才執行 `workspace apply --live PLAN`。 |

## 如何選擇匯出檔案

- 保留完整的 Classic 匯出目錄。索引和資料夾清單記錄了面板 JSON 以外的位置資訊。`raw/` 可供 Classic 比對與還原，權限清單另外保存。
- Grafana 網頁匯入可使用 `prompt/`，單張分享可匯出至 `share/`。加上 `--share-externally` 可讓接收者重新選擇資料來源。檔案佈建使用 `provisioning/`。
- 原生 `resource-v1/` 和 `resource-v2/` 保存 API 物件。原生匯入支援 v2。同時有 raw 和 v2 時，預設會先探測 v2 集合。集合回傳 404 且有 raw 才能改用 Classic。單張面板回傳 404 可能代表要新增，權限或伺服器錯誤會中止探測。
- 明確指定 v2 時，目標必須支援該 API。自動模式下，`--ensure-folders` 等 Classic 專用參數會選用 Classic。詳見 [dashboard import](../../commands/zh-TW/dashboard-import.md) 的命名空間與選擇規則。

## 成功判準

目標 UID 和資料夾符合預期。重跑相同的 Classic 更新預覽時，沒有變更的面板會顯示 `no_change`。

## 失敗時先檢查

預覽無法鎖定版本，也不能證明有寫入權限。請核對組織、資料夾、UID 和資料來源。由檔案佈建或 Git Sync 管理的面板，應修改原始來源。若批次寫入中斷，先回查中斷的項目，再重新預覽。

資料來源匯出檔可能只保留憑證的占位符。請在[匯入資料來源](../../commands/zh-TW/datasource-import.md)時另行提供缺少的值。分享或提交 Git 前，仍要檢查查詢、網址、標籤及自訂欄位。

---
[⬅️ 上一章：開始使用](getting-started.md) | [🏠 回首頁](index.md) | [➡️ 下一章：Dashboard 管理](dashboard.md)
