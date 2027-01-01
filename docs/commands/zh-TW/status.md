# `grafana-util status`

`status live` 成功產生報告後，仍請檢查各領域的狀態和建議動作。HTTP 錯誤會列出狀態碼及查核建議，省略伺服器錯誤原文。健康資訊只保留可取得的資料庫狀態、版本及 commit。

## Root

執行 `grafana-util status overview --dashboard-export-dir ./dashboards/raw --output-format interactive` 開啟本機概覽。按 `Tab` 移動焦點，按 `h` 查看完整摘要。視窗不足 90 欄時只顯示目前區域，90 到 139 欄並排兩區，140 欄以上顯示四區。

`status live` 預設檢查 Dashboard、Datasource、Alert 和 Access。指定 `--sync-summary-file` 或 `--package-test-file` 時加入 Sync。指定 `--promotion-summary-file`、`--mapping-file` 或 `--availability-file` 時加入 Promotion。檔案必須是可讀的 JSON 物件。流程資料不完整時仍可能顯示 partial。

CI 升級時請留意，即時報告有四到六個領域。先用 `domains[].id` 確認必要流程都在報告內，再判斷 `overall.status`。ready 只涵蓋本次檢查範圍。`status staged` 報告維持原有範圍。

本機 Dashboard 報告會提示多資料來源及掃描範圍內未引用的項目。`orphaned-datasources` 只表示這次沒掃到引用，其他面板或告警仍可能用到這些來源。

獨立告警可正常使用，`status live` 不要求規則綁定 Dashboard 或面板。看不到通知策略時會提示確認路由。讀取失敗仍會標示資料不完整。清單顯示 ready 不代表已驗證通知送達。

即時與本機檢查均允許未設定靜音時段、通知範本或預設資料來源。多個預設資料來源仍會提示。CI 若有特定要求，請直接檢查清單中的對應項目。

說明：用同一組指令查看線上 Grafana 與本機檔案的狀態。

適用時機：想檢查是否可繼續、看整體摘要、匯出離線檢閱資料，或直接查詢線上資源，但還不打算修改 Grafana 時。

說明：`status` 是唯讀入口。`live` 檢查線上 Grafana 目前是否可繼續，`staged` 檢查本機檔案，`overview` 看整個專案的摘要，`snapshot` 匯出 Dashboard、資料來源與存取清單供離線檢閱，`resource` 則在還不需要完整領域流程時直接查詢線上資源。

範例：

```bash
# 檢查線上 Grafana 是否可連線及其健康狀態。
grafana-util status live --profile prod --output-format yaml
# 以互動介面開啟線上概覽。
grafana-util status overview live --url http://localhost:3000 --basic-user admin --basic-password admin --output-format interactive
```

相關指令：`grafana-util export`、`grafana-util workspace`、`grafana-util config profile`。

## 指令分組

- 線上唯讀：`live`、`capabilities`、`overview`、`resource`、`snapshot export`
- 本機檢閱：`staged`、`overview`、`snapshot review`

## 成功判斷

- 開啟更深入的指令頁面前，就能確定下一步要用哪種讀取方式
- 線上檢查、本機檢閱與 snapshot 檢閱都在同一個可預期的命名空間下
- 不必完整匯出或進入特定領域流程，也能直接查詢通用資源

## 失敗檢查

- 線上指令回傳的資料比預期少時，先確認認證範圍及組織可見度
- 本機概覽看起來不完整時，先核對輸入目錄與檔案路徑，再懷疑解析有問題
- 若後續有自動化程式讀取輸出，請在子指令明確指定 `--output-format`

## `live`

告警規則 API 回傳 404 時，狀態為 `partial`，原因是 `live-api-unavailable`。只有成功讀到空清單才能判斷沒有規則。Access 只在組織使用者 API 回傳 404 時改查全域使用者，此時人數涵蓋整台伺服器。

說明：讀取線上 Grafana，產生是否可繼續的檢查結果。

JSON/YAML 輸出會包含共用 project status contract：`kind`、`schemaVersion`、
`toolVersion`、`scope`、`overall`、`domains`、`topBlockers`、`nextActions`。
live 輸出也會從 Grafana `GET /api/health` 補上 `discovery.instance`。
成功時會有 `source: api-health`、`status: available`，以及 `database`、
`version`、`commit` 等 health 欄位。若 health 讀取失敗，
`discovery.instance.status` 會是 `unavailable` 並帶 `error`；這不會單獨把
domain readiness 判成 blocked。

成功時的 instance metadata：

```json
{
  "discovery": {
    "instance": {
      "source": "api-health",
      "status": "available",
      "health": {
        "database": "ok",
        "version": "12.4.0",
        "commit": "abc123"
      }
    }
  }
}
```

health 讀取失敗時：

```json
{
  "discovery": {
    "instance": {
      "source": "api-health",
      "status": "unavailable",
      "error": "..."
    }
  }
}
```

automation 如果需要 Grafana build 資訊，讀
`discovery.instance.health.version` 與 `discovery.instance.health.commit`。
判斷是否可繼續時，仍應讀 `overall` 與 `domains`。

## `staged`

說明：檢查本機檔案，判斷是否可繼續。

```bash
# 在 preview 或 apply 前檢查本機的 desired-state 檔案。
grafana-util status staged --desired-file ./desired.json --output-format json
```

## `capabilities`

用途：在選擇 dashboard 工作流程前，確認目前憑證及指定 Grafana namespace
可讀取哪些 dashboard 清單 API。

```bash
# 使用 prod 設定檔檢查 dashboard API 是否可讀取。
grafana-util status capabilities --profile prod --namespace default --output-format json
```

此命令只送出三次 GET，各帶 `limit=1`：Classic
`/api/search?type=dash-db&page=1`，以及 `/apis/dashboard.grafana.app/` 下的
`v1`、`v2` dashboard collection。不翻頁、不修改 Grafana。
必須明確指定 `--namespace`；請填入該 Grafana 實例使用的 namespace。
`--org-id` 另行限定組織，不會替你選擇 namespace。

JSON/YAML 包含 `kind: grafana-dashboard-api-capabilities`、`schemaVersion: 1`、
`namespace` 及 `probes`。每筆 probe 包含 `api`、`path`、`status`、`detail`；
收到非成功 HTTP 回應時另有 `httpStatus`。
有效的空清單也算 `available`，但只代表清單讀取成功，不代表有寫入權限、
清單完整，或某份 dashboard 文件一定可匯入。結果只記錄本次觀察，不快取。

| 狀態 | 意義 |
| --- | --- |
| `available` | 回應符合預期清單格式。 |
| `unauthorized` | HTTP 401；修正認證後重試。 |
| `forbidden` | HTTP 403；確認讀取權限後重試。 |
| `not-served` | HTTP 404；指定路由或 namespace 找不到。 |
| `failed` | 其他 HTTP 錯誤（含 5xx）或傳輸失敗。 |
| `malformed-response` | JSON 無效、無本文，或清單格式不符。 |

401/403、404、失敗及格式不符，都不能判定整個實例是否支援該 API。
尤其 404 可能來自指定 namespace 或代理路由。命令會輸出全部 probe 結果；
即使某次 probe 失敗，命令仍成功結束，automation 應檢查各筆 `status`。
本機參數無效或連線設定失敗仍會回報命令錯誤。
報告不包含憑證、回應本文或傳輸錯誤的細節。

路由及清單語意參照官方
[Dashboard API](https://grafana.com/docs/grafana/latest/developer-resources/api-reference/http-api/dashboard/)
與 [Classic search API](https://grafana.com/docs/grafana/latest/developer-resources/api-reference/http-api/api-legacy/folder_dashboard_search/)。

## `overview`

說明：摘要本機檔案，或開啟線上概覽。

```bash
# 摘要本機匯出的 dashboard 與告警目錄。
grafana-util status overview --dashboard-export-dir ./dashboards/raw --alert-export-dir ./alerts --output-format table
```

## `snapshot`

說明：匯出 Dashboard、資料來源與存取清單供離線檢閱，或檢閱已匯出的內容。

```bash
# 匯出 snapshot bundle，供之後離線檢閱。
grafana-util status snapshot export --profile prod --output-dir ./snapshot
```

## `resource`

說明：透過通用的唯讀查詢，查詢支援的線上 Grafana 資源。

```bash
# 列出通用資源查詢支援的 selector。
grafana-util status resource describe dashboards --output-format json
```
