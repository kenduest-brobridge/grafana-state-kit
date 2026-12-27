# `grafana-util status resource`

## 用途
用通用、唯讀的查詢介面讀取少數幾種 live Grafana 資源。

## 何時使用
當你需要先做唯讀的 live lookup，但 `dashboard`、`alert`、`datasource`、`access`、`workspace` 還沒有對應的高階工作流時，可以先用這個命名空間。

## 說明
這個命名空間刻意比主要維運工作流更通用、更窄。它的目的不是取代既有的高階操作，而是提供一條唯讀資源查詢路徑，讓你能先檢查少數支援的 live Grafana resource kinds。把它當成通用查詢工具，不是日常 mutation 的主入口。

## 使用方式
- 先用 `status resource describe` 看各 kind 的 selector 格式與 endpoint 形狀。
- 先用 `status resource kinds` 看目前支援哪些 live resource kinds。
- 需要盤點某一類資源時，用 `status resource list <kind>`。
- 使用 `status resource get <kind>/<identity>` 讀取單筆資料。可用欄位依資源種類而異。

## 匯出清單與離線比對
用不含機密的 `--source-id` 代表同一個實例、組織與讀取權限範圍。任一項改變時請換代號。離線比對會檢查代號、namespace 和資源種類是否一致，無法向伺服器核實代號。每次讀取請指定新檔名。

```bash
# 儲存 dev 的變數摘要。
grafana-util status resource summary variables --profile dev --source-id dev --output-file variables.json
# 儲存變數基準快照。
grafana-util status resource export variables --profile lab --source-id lab-org1 --output-file before.json
# 再次擷取相同範圍以供比對。
grafana-util status resource export variables --profile lab --source-id lab-org1 --output-file after.json
# 比對兩份本機資源快照。
grafana-util status resource diff --before before.json --after after.json
# 匯出 lab 的記錄規則。
grafana-util status resource export recording-rules --api-mode v1beta1 --profile lab --source-id lab-org1 --output-file rules.json
```

目前可匯出 `variables`（auto 或 v2），以及須指定 v1beta1 的 `app-alert-rules`、`recording-rules`、`rule-sequences`。檔案經過遮蔽，不可匯入。保留名稱、UID、資料夾、資源版本，並依種類列出變數型別、規則暫停狀態與運算式數量，或序列內的規則數。查詢、任意標籤、自由註解與連線憑證均排除。分享前仍請檢查識別資料。

API 讀取失敗時，程式以非零狀態退出，只寫入失敗紀錄，不留部分清單。存取遭拒標記為 `unauthorized`，其他讀取錯誤標記為 `unknown`。排除問題後請換新檔名重試。離線 diff 輸出 JSON，只比較可見清單和版本。確定有變更（`changed`）或無變更（`unchanged`）時退出碼為 0。消失的名稱預設列為 `unknown`。若確認兩次都有完整讀取權限，可加 `--full-visibility` 將消失的名稱列為 `deleted`。資料不足、檔案無效或範圍不一致時退出碼非零。

## 目前支援的 kinds
- `dashboards`
- `folders`
- `datasources`
- `alert-rules`
- `orgs`
- `playlists`（stable v1，唯讀）
- `variables`（全域變數，穩定版 v2，只列識別資料）
- `app-alert-rules`、`recording-rules`、`rule-sequences`（只列識別資料，須指定 `--api-mode v1beta1`）。原有的 `alert-rules` 仍使用 provisioning API。
- `receivers`、`routing-trees`、`template-groups`、`time-intervals`、`inhibition-rules`
- `secure-values`（只讀 metadata；會防禦性移除 `spec.value`）

## 輸出
- `kinds` 支援 `text`、`table`、`json`、`yaml`
- `list` 支援 `text`、`table`、`json`、`yaml`
- `get` 支援 `text`、`table`、`json`、`yaml`
- `--api-mode` 支援 `auto`、`legacy`、`v1`、`v2`、`v1beta1`。
- Dashboard `auto` 依序嘗試 App Platform v2、v1、classic，folder 先試 v1 再走 classic。只有集合首頁回傳 404 才切換介面。單筆 404 時會用 `limit=1` 查同一集合，集合可讀就保留單筆錯誤。後續分頁失敗會回報清單不完整。Grafana 可以停用數字 ID 路由，查詢資料來源時優先使用 UID。
- Notification 與 secure-value 是 public preview，必須明確指定 `--api-mode v1beta1`，不會由 `auto` 自動 probe。
- `--namespace` 指定 App Platform namespace，預設 `default`。
- Playlist 的 `auto` 與 `v1` 使用 `playlist.grafana.app/v1`，會跟隨
  continuation token 分頁並驗證資源身分。其他 API mode 會被拒絕；
  HTTP 錯誤（包含 404）會直接回報，不會改讀已棄用的 API。

## 建議模式
- Stable dashboard/folder inspection 優先用 `auto`；script 需要固定 envelope 時指定 `v1` 或 `v2`，classic-only 使用 `legacy`，preview resource 才使用 `v1beta1`。

## 範例
```bash
# 列出輪播清單。
grafana-util status resource list playlists --profile prod --namespace default --output-format table
# 查看 ops 輪播清單的設定。
grafana-util status resource get playlists/ops-rotation --profile prod --namespace default
# 查看輪播清單支援的 API 與選取方式。
grafana-util status resource describe playlists
```

```bash
# 說明目前支援的 live resource kinds 與 selector 格式。
grafana-util status resource describe
```

```bash
# 顯示目前支援的 resource kinds。
grafana-util status resource kinds
```

```bash
# 從本機 Grafana 列出 live dashboards。
grafana-util status resource list dashboards --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# 以 YAML 取得單一 datasource payload。
grafana-util status resource get datasources/prom-main --profile prod --output-format yaml
```

```bash
# 有需要時，強制 legacy 相容模式。
grafana-util status resource get datasources/10 --api-mode legacy
```

```bash
# 透過明確的 preview API 檢查 Grafana 13 notification receivers。
grafana-util status resource list receivers --api-mode v1beta1 --namespace default --profile prod --output-format json
```

`secure-values` 只提供唯讀 metadata inspection，沒有 export 或 mutation 路徑；即使異常 server 回傳 `spec.value`，也會先移除再交給 renderer。

## 相關指令
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource list](./resource-list.md)
- [resource get](./resource-get.md)
- [resource export](./resource-export.md)
- [resource diff](./resource-diff.md)
- [dashboard](./dashboard.md)
