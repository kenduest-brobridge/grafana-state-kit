# `grafana-util status resource list`

## 用途
列出某一種目前支援的 live Grafana resource kind。

## 何時使用
當你需要某一種支援資源的唯讀 live inventory，但還不需要進入更高階的 domain workflow 時，使用這個指令。

## 重點旗標
- 位置參數 `KIND`：`status resource kinds` 列出的 stable 或 Grafana 13 preview kind
- `--profile`、`--url`、`--token`、`--basic-user`、`--basic-password`：live Grafana 連線設定
- `--output-format`：選擇 `text`、`table`、`json` 或 `yaml`
- `--api-mode`：`auto`、`legacy`、`v1`、`v2`，或明確的 preview `v1beta1`
- `--namespace`：App Platform namespace，預設 `default`

## 儲存庫同步狀態

用 `grafana-util status resource list repositories --api-mode v1beta1 --profile lab` 查最近回報的同步狀態與完成時間。Grafana 13.4.1 測得此介面，12.0.0 與 12.4.18 回傳 404。空清單或 `unknown` 都無法確認同步成功。

## 識別資料

Preferences v1 已在 Grafana 13.4.1 驗證。Grafana 12.0.0、12.0.10 和 12.4.18 完成啟動後，此路徑均回傳 404。

用 `grafana-util status resource list preferences --profile lab` 查看目前身分可讀的偏好物件。結果只列名稱、命名空間及資源版本，範圍依呼叫者而異。名稱可能識別使用者或團隊，請勿貼到公開紀錄。僅使用 v1，不會自動改查 v1alpha1。

Grafana 13.4.1 的 `variables` 與三種 App Platform 規則在所有格式都只列識別資料，排除查詢、`spec`、狀態和任意註解。單筆查詢請用 `metadata.name`。Grafana 12.0.10 與 12.4.18 的這些路徑回傳 404。

## 範例
```bash
# 列出 lab 的 v2 變數。
grafana-util status resource list variables --profile lab --api-mode v2 --output-format json
# 透過預覽版 API 列出應用程式告警規則。
grafana-util status resource list app-alert-rules --profile lab --api-mode v1beta1 --output-format json
```

```bash
# 從本機 Grafana 以表格列出 dashboards。
grafana-util status resource list dashboards --url http://localhost:3000 --basic-user admin --basic-password admin
```

```bash
# 以 YAML 列出 folders。
grafana-util status resource list folders --profile prod --output-format yaml
```

```bash
# 以 JSON 列出 alert rules。
grafana-util status resource list alert-rules --profile prod --output-format json
```

## 相關指令
- [resource](./resource.md)
- [resource describe](./resource-describe.md)
- [resource kinds](./resource-kinds.md)
- [resource get](./resource-get.md)
