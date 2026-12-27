# datasource import

即使 `datasource diff` 顯示內容相同，使用 `--replace-existing` 仍可能增加 Grafana 資料來源版本。設定一致且不需輪替密碼時，可略過更新。匯出檔無法核對機密值。

批次寫入中斷時，標準錯誤會列出已收到成功回應的項目、停止位置及後續未嘗試數量。先讀回停止的那筆，再決定是否重試。
回復時複製原始匯出目錄，在副本只保留需回復的資料來源並同步調整 `datasourceCount`，先用 `--dry-run` 核對。機密需另外提供。計數只涵蓋該組織的預定寫入。

目錄可直接指定，也可沿用 `--input-dir`。兩種寫法只能選一種。以下只做預覽，移除 `--dry-run` 會嘗試寫入。

```bash
# 預覽 dev 的資料來源變更。
grafana-util datasource import ./datasources --profile dev --dry-run --output-format json
```

## 用途
用 Grafana API 匯入 datasource inventory。

## 何時使用
當您有本地 dataworkspace package 或 provisioning 樹，想把它推進 Grafana，無論是實際執行或 dry run，都可以使用這個指令。

## 重點旗標
- `--input-dir`：inventory 或 provisioning 輸入的來源路徑。
- `--input-format`：選擇 `inventory` 或 `provisioning`。
- `--org-id`、`--use-export-org`、`--only-org-id`、`--create-missing-orgs`：控制跨 org 路由。
- `--replace-existing`、`--update-existing-only`、`--require-matching-export-org`：匯入安全與重整控制。
- `--secret-values`：在匯入時解析佔位秘密值。
- `--secret-values-file`：從 JSON 檔提供佔位秘密值，供匯入時解析。
- `--dry-run`、`--table`、`--json`、`--output-format`、`--no-header`、`--output-columns`、`--list-columns`、`--progress`、`--verbose`：預覽與回報控制。若要用唯讀終端機 review，可用 `--output-format interactive`；若想看完整 dry-run 表格欄位，可用 `--output-columns all`。
- dry-run 輸出可包含 `target_uid`、`target_version`、`target_read_only` 與 `blocked_reason`，讓 read-only 或 provisioned target 在 live import 前就可見。

## 範例
```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --profile prod --input-dir ./datasources --dry-run --table
```

```bash
# live import 前先用互動式畫面 review datasource actions。
grafana-util datasource import --profile prod --input-dir ./datasources --dry-run --output-format interactive
```

```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --url http://localhost:3000 --basic-user admin --basic-password admin --input-dir ./datasources --use-export-org --only-org-id 2 --create-missing-orgs --dry-run --json
```

```bash
# 用 Grafana API 匯入 datasource inventory。
grafana-util datasource import --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --input-dir ./datasources --dry-run --table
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
