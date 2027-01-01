# 維運導引手冊 (Operator Handbook)

## 語言切換

- 繁體中文手冊：[目前頁面](./index.md)
- English handbook: [英文手冊](../en/index.md)
- 繁體中文指令參考：[指令參考](../../commands/zh-TW/index.md)
- English command reference: [Command Reference](../../commands/en/index.md)

---

| 任務 | 從這裡開始 |
| :--- | :--- |
| 安裝、連線並確認 Grafana 可連線 | [開始使用](getting-started.md) |
| 備份 dashboard | [可靠的備份](scenarios.md) |
| 參考實用的命令步驟 | [實戰錦囊與最佳實踐](recipes.md) |
| 從備份還原既有 dashboard | [dashboard restore](../../commands/zh-TW/dashboard-restore.md) |
| 套用前審查本地 workspace | [Workspace 審查與狀態](status-workspace.md) |
| 排查失敗的命令 | [疑難排解與名詞解釋](troubleshooting.md) |

## 採用前後對照

| 採用前 | 採用後 |
| :--- | :--- |
| 維運人員在 live UI、本地 JSON 修改與一次性腳本之間切換，缺少共同的審查紀錄。 | 先從角色路徑進來，再依序走 status、workspace review 與 domain 指令文件，最後才套用變更。 |
| 一開始就翻指令參考，結果 workflow 問題變成找 flag。 | 先用手冊決定工作 lane 與要留下的 evidence，再到指令參考查精確語法。 |

## 成功判準

- 你能判斷眼前工作應該先看 live status、workspace review、dashboard evidence、alert planning、datasource handling，還是 access management
- 每個下一步命令都有明確原因與可審查產物，而不是靠記憶拼 flags
- 指令參考是在 workflow 選定後才拿來查精確語法

## 失敗時先檢查

- 如果你不確定該檢查 live state 還是 staged files，先看 [Workspace 審查與狀態](status-workspace.md)
- 如果你還沒選工作 lane 就開始找 flags，先回到角色路徑
- 如果某頁讀起來像功能清單，切到更接近你手上問題的任務章節

## 如何閱讀這本手冊

1. 先看工具是拿來做什麼。
2. 再看開始使用章節。
3. 依照自己的角色或任務選章節。
4. 需要精確 subcommand 或 flags 時，切到指令參考。

## 書本結構

### 第 1 部：起步

- [這個工具是做什麼的](what-is-grafana-util.md)
- [開始使用](getting-started.md)

### 第 2 部：角色路徑

- [新手快速入門](role-new-user.md)
- [SRE / 維運角色導讀](role-sre-ops.md)
- [自動化 / CI 角色導讀](role-automation-ci.md)

### 第 3 部：操作面

- [Workspace 審查與狀態](status-workspace.md)
- [Dashboard 管理](dashboard.md)
- [Data source 管理](datasource.md)
- [告警治理](alert.md)
- [Access 管理](access.md)

### 第 4 部：設計原則

- [系統架構與設計原則](architecture.md)

### 第 5 部：參考與排錯

- [維運情境手冊](scenarios.md)
- [實戰錦囊與最佳實踐](recipes.md)
- [技術參考手冊](reference.md)
- [疑難排解與名詞解釋](troubleshooting.md)

## 依角色閱讀

- 新使用者：先看 [這個工具是做什麼的](what-is-grafana-util.md)，再看 [新手快速入門](role-new-user.md)，最後看 [開始使用](getting-started.md)。
- SRE / 維運人員：先看 [SRE / 維運角色導讀](role-sre-ops.md)，再看 [Workspace 審查與狀態](status-workspace.md)、[Dashboard 管理](dashboard.md)、[Data source 管理](datasource.md)、[疑難排解與名詞解釋](troubleshooting.md)。
- 身份 / 權限管理者：先看 [Access 管理](access.md)，再看 [技術參考手冊](reference.md)，最後切到 [指令參考](../../commands/zh-TW/index.md)。
- 自動化 / CI 維護者：先看 [自動化 / CI 角色導讀](role-automation-ci.md)，再看 [技術參考手冊](reference.md)，需要精確終端機語法時再看 [指令參考](../../commands/zh-TW/index.md)。
- 維護者 / 架構師：先看 [系統架構與設計原則](architecture.md)，再看 [開發者指南](../../DEVELOPER.md) 與 [docs/internal/README.md](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/internal/README.md)。

## 閱讀提示

- 頁尾的 `Next` 與 `Previous` 才是建議的連續閱讀方式。
- 手冊負責流程與脈絡，指令參考負責精確語法。
- 如果你要的是 terminal 風格的查找，直接開指令參考或 manpage，不要從記憶裡拼旗標。
- 如果某一頁看起來像功能清單，請先問自己：這頁是在幫我決定下一步，還是在幫我查 flags。前者留在手冊讀，後者切到指令參考。
