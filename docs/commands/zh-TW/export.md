# export

## 用途
匯出 Grafana 資源供備份、遷移或查詢。用 CLI 還原儀表板時，請使用 raw 檔案。分享檔、摘要與備份請分開保存。

## 哪些檔案能用來還原？

| 檔案 | 使用方式 |
| --- | --- |
| 儀表板 `raw/` 或原生 `resource-v2/` 匯出 | 保留索引、資料夾資訊與目錄結構。用 [dashboard import](./dashboard-import.md) 加 `--dry-run` 預覽。 |
| 儀表板 `prompt/` 或 `share/` | 透過 Grafana 選擇目標資料來源。分享檔可能已移除資料夾或資料來源關聯，請另留原始備份。 |
| 告警 `raw/` | 用 [alert import](./alert-import.md) 預覽，另行確認通知聯絡點的密鑰。 |
| 資料來源清單或 provisioning 檔案 | 確認格式與目標組織。缺少的密鑰可用 [datasource import](./datasource-import.md) 的 `--secret-values-file` 補上，密鑰檔請分開保存。 |
| [資源摘要](./resource-export.md) | 只能比對清單內的欄位，無法還原資源。 |

即使重新命名，儀表板匯入仍會拒絕含有 v2 外部查詢標記或 Classic 資料來源提示的檔案。沒有這些標記的分享檔可能與原生檔案相同，改檔名也無法補回已移除的關聯。

## 子命令

### 備份與 artifact 擷取
- `export dashboard`：匯出 dashboards 的 raw、prompt、provisioning 三條 lane。
- `export alert`：把 alert resources 匯出成在地 artifact tree。
- `export datasource`：匯出 datasource inventory 供 review 或 restore。

### Access inventory 擷取
- `export access user`：匯出 Grafana users。
- `export access org`：匯出 Grafana org inventory。
- `export access team`：匯出 Grafana teams。
- `export access service-account`：匯出 service accounts。

## 範例
### Dashboard 備份
```bash
# 執行這個範例指令。
grafana-util export dashboard --output-dir ./dashboards --overwrite
```

### Alert 備份
```bash
# 執行這個範例指令。
grafana-util export alert --output-dir ./alerts --overwrite
```

### Datasource inventory
```bash
# 執行這個範例指令。
grafana-util export datasource --output-dir ./datasources
```

### Access inventory
```bash
# 執行這個範例指令。
grafana-util export access service-account --output-dir ./access-service-accounts
```

## 相關指令

- [dashboard export](./dashboard-export.md)
- [alert export](./alert-export.md)
- [datasource export](./datasource-export.md)
- [access](./access.md)
