# Grafana Utilities 維運指南（繁體中文）

從[繁體中文手冊首頁](./user-guide/zh-TW/index.md)開始，或直接選擇下方的操作主題。

日常作業可搭配連線設定檔，直接使用 `dashboard`、`datasource`、`alert` 或 `access`。需要一次檢查多種資源的變更時，再使用 `workspace`。

匯入面板前先執行 `grafana-util --version` 和 `grafana-util dashboard import --help`。已發布的 **v0.14.0** 必須加 `--dry-run` 才能預覽。本分支（**v0.15.0**，尚未發布）的 `dashboard import` 預設預覽，`--yes` 只新增缺少的面板。`--overwrite` 會直接寫入，預覽覆寫請加 `--dry-run`。

## 手冊章節

- [手冊首頁](./user-guide/zh-TW/index.md)
- [這個工具是做什麼的](./user-guide/zh-TW/what-is-grafana-util.md)
- [開始使用](./user-guide/zh-TW/getting-started.md)
- [系統架構與設計原則](./user-guide/zh-TW/architecture.md)（讀寫邊界、匯出格式、raw/v2 協商規則）
- [Dashboard 手冊](./user-guide/zh-TW/dashboard.md)
- [Datasource 手冊](./user-guide/zh-TW/datasource.md)
- [Alert 手冊](./user-guide/zh-TW/alert.md)
- [Access 手冊](./user-guide/zh-TW/access.md)
- [狀態檢查與選用 Workspace 批次作業](./user-guide/zh-TW/status-workspace.md)
- [情境手冊](./user-guide/zh-TW/scenarios.md)
- [實戰錦囊與最佳實踐](./user-guide/zh-TW/recipes.md)
- [參考手冊](./user-guide/zh-TW/reference.md)
- [疑難排解與名詞解釋](./user-guide/zh-TW/troubleshooting.md)

## 常用指令參考

- [指令參考總覽](./commands/zh-TW/index.md)
- [dashboard export](./commands/zh-TW/dashboard-export.md) · [dashboard import](./commands/zh-TW/dashboard-import.md) · [dashboard restore](./commands/zh-TW/dashboard-restore.md)
- [datasource import](./commands/zh-TW/datasource-import.md) · [alert import](./commands/zh-TW/alert-import.md) · [alert restore](./commands/zh-TW/alert-restore.md)

從備份還原時，`dashboard restore --yes` 只更新既有面板。若要還原 Grafana 保存的歷史版本，請看 [dashboard history](./commands/zh-TW/dashboard-history.md)。
