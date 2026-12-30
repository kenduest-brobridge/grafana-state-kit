# dashboard restore

## 用途

`grafana-util dashboard restore ./before --profile dev` 預覽現有面板的更新，目標缺少的 UID 會略過。要還原 Grafana 內的某個歷史版本，請看 [dashboard history](./dashboard-history.md)。

若只要補回缺少的面板，先用 `grafana-util dashboard import ./before --profile dev --missing-only` 預覽，核對後再加 `--yes`。既有 UID 會略過。

## 何時使用

要復原先前覆寫的面板，可指定 Classic 或原生 v2 檔案或目錄。寫入前先核對後續編輯。

## 重點旗標

- `--output-format` 可選 table（預設）、text 或 json，也可用 `--json`。一個或多個既有組織的 JSON 預覽會在頂層 `ifMatch` 回傳與標準錯誤輸出相同的指紋。
- `--yes` 只寫入現有面板。
- `--if-match @preview.json` 可選用，會讀取頂層 `ifMatch` 比對整批選取項目。也可直接傳入 SHA-256 指紋。
- 覆寫前會在輸入路徑或所屬匯出目錄（含索引）旁自動建立獨立的 `before-*` 私人備份目錄。可用 `--backup-dir` 自訂位置。預覽不建立備份。
- `--use-export-org` 使用 Basic auth 將 Classic 備份還原至既有組織。

## 範例

```bash
# 儲存面板的還原預覽。
grafana-util dashboard restore ./before --profile dev --json > preview.json
# 將 preview.json 存在輸入目錄外，核對後再寫入。
grafana-util dashboard restore ./before --profile dev --if-match @preview.json --backup-dir "$HOME/dashboards-current" --yes
# 依原始組織分別預覽還原結果。
grafana-util dashboard restore ./before/orgs --profile admin --use-export-org
```

## 失敗檢查

此捷徑沿用 `import --update-existing-only`，未加 `--yes` 時只預覽。執行預覽列出的 import 指令前，先確認是否含 `--yes`。多組織備份請用 Basic auth 執行 `grafana-util dashboard restore ./before/orgs --profile admin --use-export-org`，核對組織後再加上 `--yes`。還原不會刪除新面板、重建資料夾或復原權限。

指定 `--resource-namespace` 時限定原生 v2，無法使用時停止。Classic 可搭配 Basic auth 和 `--org-id` 指定單一組織。

中斷後請在相同目標分別比對輸入與備份。Classic 可用 `dashboard diff --ignore-version` 比對內容，重試前仍須核對線上版本。斷線的請求可能已寫入，強制終止也可能沒有摘要。
