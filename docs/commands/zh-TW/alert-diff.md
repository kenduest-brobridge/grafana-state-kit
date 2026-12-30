# `grafana-util alert diff`

聯絡點的文字與 JSON 比對會列出 `settings.url` 等已知欄位名稱，其他變動的鍵以 `unknownChangedFieldCount` 計數。整組巢狀標頭視為一個欄位。兩種輸出都隱藏設定值和自訂標頭名稱。遮蔽標記相同不代表機密相同。

`alert export` 產生的 Classic `raw/` JSON 可用於 `alert diff` 和 `alert import`。`status resource export` 匯出的原生規則快照已遮蔽部分欄位，只供盤點比對。若要匯入單一原生規則，請準備完整的 `metadata` 和 `spec`，用 `workspace import-resource` 預覽。

結束碼 `0` 表示比對項目一致，`1` 表示有差異（含缺項），`2` 表示比對失敗。CI 遇到 `2` 時請停止處理結果並檢查標準錯誤輸出。使用 `--output-format json` 時，比對完成會輸出一份 JSON 文件。

目錄可直接指定，也可沿用 `--diff-dir`。兩種寫法只能選一種。

```bash
# 比對匯出的告警和 dev 現況。
grafana-util alert diff ./alerts --profile dev --output-format json
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。


## 目的

比較本機 alert 匯出檔與線上 Grafana 資源的差異。

## 使用時機

- 在匯入或規劃之前，先檢查原始匯出目錄與 Grafana 的差異。
- 將 diff 以純文字或結構化 JSON 呈現。

## 主要旗標

- `--diff-dir` 可指定完整匯出或 `raw/` 目錄。
- `--output-format text` 為預設格式，`--output-format json` 輸出結構化 JSON。
- `--json` 仍保留作為相容旗標，等同於 `--output-format json`。
- `--dashboard-uid-map` 與 `--panel-id-map` 用來在比較時修正關聯的 alert 規則。

## 範例

```bash
# 比較本機 alert 匯出檔與線上 Grafana 資源的差異。
grafana-util alert diff ./alerts/raw --profile dev
```

```bash
# 比較本機 alert 匯出檔與線上 Grafana 資源的差異。
grafana-util alert diff ./alerts/raw --profile dev --output-format json
```

## 相關命令

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert import](./alert-import.md)
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)

CLI schema 快速查詢：

- `grafana-util alert diff --help-schema`
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)
