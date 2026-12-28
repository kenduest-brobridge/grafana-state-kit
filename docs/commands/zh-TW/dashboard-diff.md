# dashboard diff

退出碼 `0` 表示一致，`1` 表示完成比對且發現差異或缺少面板。兩者都會將報告寫到標準輸出。`2` 表示比對失敗，例如輸入無效或認證失敗。請查看標準錯誤輸出，忽略未完成的報告。

標準錯誤輸出的 `selected=` 顯示實際選用的格式。混合備份使用 `--input-format auto` 時優先選用可用的 v2 API。集合回傳 404 時可改用備份內獨立的 Classic 副本。認證失敗或伺服器錯誤會停止比對。

可直接指定一個 JSON 檔或目錄，也可沿用 `--input-dir`。單檔會自動辨識格式，忽略相鄰檔案。目錄預設沿用 Classic 的 `raw`。混合備份請在同一目標和 namespace 比對及匯入，兩者都指定 `--input-format auto`。若匯入使用 `--ensure-folders` 等 Classic 專用選項，兩者都改用 `--input-format raw`。

raw 面板未內嵌資料夾資訊時，diff 會依匯出索引和資料夾清單與 Grafana 比對。預設會列出版本差異。加上 `--ignore-version` 只略過 Dashboard 最外層的版本號，仍會比對資料夾及面板外掛版本等內層欄位。

```bash
# 比對備份和 dev，包含版本差異。
grafana-util dashboard diff ./dashboards --profile dev --output-format json
# 只比對一張面板。
grafana-util dashboard diff ./one/share/cpu.classic.json --profile dev
# 自動選擇格式，套用資料來源對應後比對。
grafana-util dashboard diff ./native --profile stage --input-format auto --map-datasource prom-dev=prom-stage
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
- `--input-dir` 可指定檔案或匯出目錄。
- `--input-format` 可選擇 `auto`、`raw`、`provisioning` 或 `resource-v2`。
- 限定原生 v2 時使用 `grafana-util dashboard diff ./native --profile dev --input-format resource-v2`。可用 `--resource-namespace` 指定目標命名空間。指定 v2 時集合不存在會停止，個別面板不存在則列為差異。發現差異時退出碼為非零，報告仍輸出到標準輸出。
- `--local`、`--run`、`--run-id`：不傳 `--input-dir`，改拿 artifact workspace 的 dashboard lane 與 Grafana 比對。
- `--import-folder-uid`：覆寫比對時的目的資料夾 UID。
- `--map-datasource OLD=NEW` 在記憶體套用與 Classic 或 v2 匯入相同的固定 UID 對應，可重複指定。要確認目標資料來源是否可用，請執行匯入預覽。
- `--context-lines` 預設顯示變動前後各三行。設為 `0` 時，文字輸出和 JSON 的 `diffText` 都只列變動行。
- `--output-format`：選擇 `text` 或 `json`。

## 範例
```bash
# 比較本地儀表板檔案與線上 Grafana 儀表板的差異。
grafana-util dashboard diff --url http://localhost:3000 --basic-user admin --prompt-password --input-dir ./dashboards/raw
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
