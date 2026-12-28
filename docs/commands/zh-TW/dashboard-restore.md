# dashboard restore

## 用途

`grafana-util dashboard restore ./before --profile dev` 預覽現有面板的更新，目標缺少的 UID 會略過。要還原 Grafana 內的某個歷史版本，請看 [dashboard history](./dashboard-history.md)。

## 何時使用

要復原先前覆寫的面板，可指定 Classic 或原生 v2 檔案或目錄。寫入前先核對後續編輯。

## 重點旗標

- `--dry-run` 只預覽，也是預設行為。用 `--json` 取得機器可讀的預覽。
- `--yes` 只寫入現有面板。
- `--if-match` 要求單一組織的預覽指紋相符。
- `--backup-dir` 在寫入前儲存現有面板。
- `--use-export-org` 使用 Basic auth 將 Classic 備份還原至既有組織。

## 範例

```bash
grafana-util dashboard restore ./before --profile dev
# 核對預覽後，先將指紋存入 FINGERPRINT 再執行。
grafana-util dashboard restore ./before --profile dev --if-match "$FINGERPRINT" --backup-dir ./current --yes
grafana-util dashboard restore ./before/orgs --profile admin --use-export-org
```

## 失敗檢查

此捷徑沿用 `import --update-existing-only`，未加 `--yes` 時只預覽。預覽列出的等效 import 指令一經執行就會寫入。多組織備份請用 Basic auth 執行 `grafana-util dashboard restore ./before/orgs --profile admin --use-export-org`，核對組織後再加上 `--yes`。還原不會刪除新面板、重建資料夾或復原權限。

指定 `--resource-namespace` 時限定原生 v2，無法使用時停止。Classic 可搭配 Basic auth 和 `--org-id` 指定單一組織。要建立缺少的面板，請使用 `import`。

指紋不符時請重新預覽。
