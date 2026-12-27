# `grafana-util status resource get`

## 用途
用 selector 取得單一目前支援的 live Grafana 資源。

## 何時使用
當你需要某一筆支援資源的 live payload，且想用比完整 export 或 inspect workflow 更簡單的逃生入口時，使用這個指令。

## 重點旗標
- 位置參數 `SELECTOR`：必填 `<kind>/<identity>`，例如 `dashboards/cpu-main` 或 `datasources/prom-main`
- `--profile`、`--url`、`--token`、`--basic-user`、`--basic-password`：live Grafana 連線設定
- `--output-format`：選擇 `text`、`table`、`json` 或 `yaml`
- `--api-mode`：`auto`、`legacy`、`v1`、`v2`，或明確的 preview `v1beta1`
- `--namespace`：App Platform namespace，預設 `default`

## 補充說明
- 資料來源優先使用 UID。數字 ID 搭配 `--api-mode legacy` 需要伺服器啟用舊版 ID 路由。在 Grafana OSS 13.4.1 測試中，同一個資料來源用 UID 可讀，用數字 ID 則回傳 404。
- selector kind 包含 stable resources，以及 `status resource kinds` 列出的 Grafana 13 preview notification 與 `secure-values`。
- `secure-values` 不會透過此指令輸出 secret material；text、table、JSON、YAML render 前都會移除 `spec.value`。
- `text` 和 `table` 摘要顯示主要欄位。需要該種類可輸出的全部欄位時請用 `json` 或 `yaml`。

## 儲存庫同步狀態

用 `grafana-util status resource get repositories/ops --api-mode v1beta1 --profile lab --output-format json` 查看 `status.sync` 及原始數值時間欄位。只讀取該儲存庫目前回報的結果，無須查工作歷史。失敗原因只顯示可辨識的固定類別，其他顯示 `unknown`。不輸出設定、遠端網址或日誌。

## 識別資料

用偏好清單回傳的名稱查單筆，例如 `grafana-util status resource get preferences/user-example --profile lab`。各輸出格式都排除設定值、註解與其他身分細節。名稱可能識別擁有者。此種類不開放快照匯出或工作區匯入。

Grafana 13.4.1 的 `variables` 與三種 App Platform 規則在所有格式都只列識別資料，排除查詢、`spec`、狀態和任意註解。單筆查詢請用 `metadata.name`。Grafana 12.0.10 與 12.4.18 的這些路徑回傳 404。

## 範例
```bash
# 依名稱讀取 region 變數。
grafana-util status resource get variables/region --profile lab --api-mode v2 --output-format json
# 查看 cpu-high 規則。
grafana-util status resource get app-alert-rules/cpu-high --profile lab --api-mode v1beta1 --output-format json
```

```bash
# 依 UID 取得單一 live dashboard。
grafana-util status resource get dashboards/cpu-main --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# 以 YAML 取得單一 datasource payload。
grafana-util status resource get datasources/prom-main --profile prod --output-format yaml
```

```bash
# 依數字 ID 取得單一 org payload。
grafana-util status resource get orgs/1 --profile prod --output-format json
```

```bash
# 偏好 legacy datasource 數字 ID path。
grafana-util status resource get datasources/10 --api-mode legacy --url http://localhost:3000
```

## 相關指令
- [resource](./resource.md)
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource list](./resource-list.md)
