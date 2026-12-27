# `grafana-util workspace`

## Root

單筆變數或規則可用 [import-resource](./workspace-import-resource.md)。一般儀表板、資料來源或告警備份可直接用各自的 import 指令加 `--dry-run`。

批次操作先看預覽，確認後再執行第二行寫入 Grafana。兩步請使用同一個 profile。

```bash
# 比對目錄和 lab，儲存計畫。
grafana-util workspace preview ./grafana-oac-repo --fetch-live --profile lab --save-plan plan.json
# 將已儲存的計畫寫入 lab。
grafana-util workspace apply --live plan.json --profile lab
```

計畫檔可能包含敏感內容，請妥善保存。需要找檔案時用 `scan`，要額外檢查時用 `test`。一般使用不用填審核人、備註或執行 CI 交接與打包。Git Sync 或由檔案管理的儀表板請修改原始來源。

## `scan`

說明：找出本機 workspace 或 staged package 裡有哪些內容。

## `test`

說明：確認本機 workspace 在結構上是否可以繼續往下走。

## `preview`

說明：顯示目前 workspace 輸入會造成哪些變動。

## `apply`

說明：把已審核的 preview 轉成 staged 或 live apply 結果。不要用 live apply 覆蓋 Git Sync-managed 或 file-provisioned dashboard；請更新它的來源。

## `package`

說明：把 dashboards、alerts、datasources 與 metadata 打包成一份可交接 artifact。

## `ci`

用於檢查套件、環境差異或跨環境部署。一般批次作業可直接使用 workspace preview 和 apply。

### 進階自動化

有部署流程需求時再用下列檢查。直接操作資源仍有各自的寫入保護。

| 需求 | 指令 |
| --- | --- |
| 依政策檢查儀表板摘要 | `dashboard policy` |
| 檢查輸入或告警是否可套用 | `workspace ci input-test`、`workspace ci alert-readiness` |
| 摘要與建立本機計畫 | `workspace ci summary`、`workspace ci plan` |
| 記錄審查或比對環境差異 | `workspace ci mark-reviewed`、`workspace ci audit` |
| 檢查套件或跨環境部署 | `workspace ci package-test`、`workspace ci promote-test` |

用 `grafana-util workspace ci --help` 查詢選項。記錄審查本身不會寫入 Grafana。
