# dashboard diff

目錄可直接指定，也可沿用 `--input-dir`。兩種寫法只能選一種。

raw 面板未內嵌資料夾資訊時，diff 會依匯出索引和資料夾清單與 Grafana 比對。預設會列出版本差異。加上 `--ignore-version` 只略過 Dashboard 最外層的版本號，仍會比對資料夾及面板外掛版本等內層欄位。

```bash
# 比對備份和 dev，包含版本差異。
grafana-util dashboard diff ./dashboards --profile dev --output-format json
# 只略過面板頂層版本。
grafana-util dashboard diff ./dashboards --profile dev --ignore-version
# 核對 Classic 匯入時的資料來源對應，只列出變動行。
grafana-util dashboard diff ./dashboards/raw --profile stage --map-datasource prom-dev=prom-stage --ignore-version --context-lines 0
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。


## 用途
比較本地儀表板檔案與線上 Grafana 儀表板的差異。

## 何時使用
當您想在匯入或釋出儀表板 bundle 之前先看出會變更哪些內容時，使用這個指令。

## 重點旗標
- `--input-dir`：拿這個匯出目錄與 Grafana 比對。
- `--input-format`：選擇 `raw` 或 `provisioning`。
- `--local`、`--run`、`--run-id`：不傳 `--input-dir`，改拿 artifact workspace 的 dashboard lane 與 Grafana 比對。
- `--import-folder-uid`：覆寫比對時的目的資料夾 UID。
- `--map-datasource OLD=NEW` 在記憶體套用 Classic 匯入的固定 UID 對應，可重複指定。要確認目標資料來源是否可用，請執行匯入預覽。
- `--context-lines` 預設顯示變動前後各三行。設為 `0` 時，文字輸出和 JSON 的 `diffText` 都只列變動行。
- `--output-format`：選擇 `text` 或 `json`。

## 範例
```bash
# 比較本地儀表板檔案與線上 Grafana 儀表板的差異。
grafana-util dashboard diff --url http://localhost:3000 --basic-user admin --basic-password admin --input-dir ./dashboards/raw
```

```bash
# 比較本地儀表板檔案與線上 Grafana 儀表板的差異。
grafana-util dashboard diff ./dashboards/raw --profile dev --output-format json
```

```bash
# 拿最新的 profile artifact workspace dashboard run 與 live Grafana 比對。
grafana-util dashboard diff --profile prod --local --output-format json
```

## 相關指令
- [dashboard export](./dashboard-export.md)
- [dashboard import](./dashboard-import.md)
- [dashboard dependencies](./dashboard-dependencies.md)
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)

CLI schema 快速查詢：

- `grafana-util dashboard diff --help-schema`
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)
