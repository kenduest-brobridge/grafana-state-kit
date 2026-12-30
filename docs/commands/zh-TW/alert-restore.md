# `grafana-util alert restore`

`[REDACTED]` 只沿用相同 UID、類型及欄位的目標現有機密，無法撤銷機密輪替。若目標缺少該機密，請在限本人讀取的副本補上，再重新預覽。

## 用途

`grafana-util alert restore ./alerts-before --profile dev` 預覽從 Classic 備份還原的結果。只更新符合的現有資源，略過目標缺少的項目。

若只要補回缺少的規則，先用 `grafana-util alert import ./alerts-before/raw/rules --profile dev --missing-only` 預覽，核對後再加 `--yes`。既有資源會略過。支援的資源類型請看 [alert import](./alert-import.md)。

## 何時使用

若要復原先前覆寫的設定，請指定覆寫前的備份。寫入前先核對後續編輯及通知政策樹。還原不會刪除後來新增的資源，也無法復原 Grafana 未回傳的機密。

## 重點旗標

- `--json` 將預覽輸出至標準輸出。請把結果存到備份目錄外的檔案。
- 加上 `--yes` 寫入時，須用 `--if-match @preview.json` 讀取預覽頂層的 `ifMatch`，或直接傳入 SHA-256 指紋。請重新預覽還原操作，不要沿用匯入時的指紋。
- 覆寫前會在輸入路徑旁自動建立`before-*` 備份目錄（Unix 上限擁有者存取）。若輸入位於有索引的匯出目錄內，備份會放在該匯出目錄旁。可用 `--backup-dir` 指定輸入目錄外的新目錄。預覽不建立備份。

## 範例

```bash
# 儲存告警資源的還原預覽。
grafana-util alert restore ./alerts-before --profile dev --json > preview.json
```

核對 `preview.json` 中要更新及略過的項目，再執行下列命令。

```bash
# 依核對過的預覽還原告警資源。
grafana-util alert restore ./alerts-before --profile dev --if-match @preview.json --yes
```

## 失敗檢查

每筆聯絡點更新前會重新檢查可見設定。若有變動，請在相同目標用 `alert diff` 分別比對輸入及備份，再重新預覽。前面的寫入可能已成功。最後檢查之後的變更及同一遮蔽標記背後的機密變更仍可能無法偵測。

## 相關命令

- [alert import](./alert-import.md)
- [alert diff](./alert-diff.md)
