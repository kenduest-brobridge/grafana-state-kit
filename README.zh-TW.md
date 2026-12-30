# grafana-state-kit
### 用命令列管理 Grafana 儀表板、資料來源、告警與權限

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/tags)

[English](./README.md) | 繁體中文

**查詢資源、備份儀表板，或直接比對本機檔案與 Grafana。**

已設定 dev 連線的話，用 `grafana-util dashboard list --profile dev` 列出儀表板，或用 `grafana-util alert list --profile dev` 查詢告警規則。

用 `grafana-util dashboard diff ./dashboards --profile dev` 比對匯出目錄。Rust 版的匯入和還原預設只預覽。核對後用 `--yes` 執行預設操作。匯入加 `--overwrite` 會直接寫入，包含更新既有資源。要預覽覆寫請用 `--overwrite --dry-run`。

批次作業可選用先看差異再執行的流程（review-first）。用 workspace 預覽（`workspace preview`）檢查變更，再用 workspace 套用（`workspace apply --live`）寫入已儲存的計畫。

先在 shell 設定 `GRAFANA_API_TOKEN`。以下只保存變數名稱，匯出後可直接比對並預覽匯入。

```bash
# 在 dev 設定檔記錄權杖的環境變數名稱。
grafana-util config profile add dev --url https://grafana.example.com --token-env GRAFANA_API_TOKEN
# 將 dev 的面板匯出至本機目錄。
grafana-util dashboard export --profile dev --output-dir ./dashboards
# 比對線上面板與本機檔案。
grafana-util dashboard diff ./dashboards --profile dev
# 預覽既有面板的更新。
grafana-util dashboard import ./dashboards --profile dev --overwrite --dry-run
```

用 `diff` 看內容差異、`dashboard plan` 看預計動作、`import` 核對實際匯入選項。預設禁止覆寫既有 UID。覆寫前備份和還原請看 `grafana-util dashboard import --help-full`。

在終端機執行 `grafana-util dashboard import ./dashboards --profile dev --interactive --overwrite --backup-dir ./before`，選取面板、核對差異後確認，寫入前會先備份。

用 `grafana-util dashboard restore ./before --profile dev` 預覽還原現有面板。若只要補回缺少的面板，請用 `grafana-util dashboard import ./before --profile dev --missing-only` 預覽，核對後再加 `--yes`。若要還原 Grafana 內的歷史版本，請看 `grafana-util dashboard history restore --help`。

`dashboard diff`、`alert diff` 和 `datasource diff` 的結束碼 `0` 表示一致，`1` 表示有差異，`2` 表示比對失敗。

只搬一張面板時，先用 `grafana-util dashboard export --profile dev --dashboard-uid cpu --output-dir ./one` 匯出，再用 `grafana-util dashboard diff ./one/share/cpu.classic.json --profile dev` 比對，並用 `grafana-util dashboard import ./one/share/cpu.classic.json --profile dev` 預覽。

面板比對與匯入都會自動辨識檔案及目錄。請從標準錯誤輸出的 `selected=` 確認格式。混合備份現在可能選用原生 v2。若要維持 Classic 或匯入時使用 `--ensure-folders`，兩個指令都加 `--input-format raw`。

匯出時 `--overwrite` 覆蓋本機檔案，匯入時會直接寫入 Grafana。執行前請核對目的地，CLI 會在標準錯誤輸出列出伺服器及範圍。覆寫儀表板、資料來源或存取權限可選用 `--if-match`，檢查預覽後是否有變更。覆寫告警則必須提供。

要回復資料來源或存取權限，使用相同的匯入命令、目的地及範圍，輸入改為備份的 `before-*` 目錄，加上 `--overwrite --dry-run` 預覽。核對後移除 `--dry-run` 寫入。備份僅涵蓋既有資源的可讀設定，無法移除新增項目或還原舊密碼。請妥善保管備份，詳見[資料來源](docs/commands/zh-TW/datasource-import.md)與[團隊權限](docs/commands/zh-TW/access-team.md)。

單組織覆寫預覽若有待寫入變更，標準錯誤輸出會列出含 `--if-match` 的指令。核對目的地後再執行。若要將備份留在專案外，請指定新路徑，例如 `--backup-dir "$HOME/dashboards-before"`。寫入中斷時，先核對備份和線上狀態再重試。腳本建議用 `--token-env` 或 `--password-env`。若以明文儲存憑證，CLI 會發出警告。

請勿將密碼或 token 直接寫在命令列或腳本中。要搬移告警，先用 `grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json` 預覽 Classic 備份。核對檔案後，把 `--dry-run --json > preview.json` 換成 `--if-match @preview.json`。備份與復原方式請見[告警匯入](./docs/commands/zh-TW/alert-import.md)及[告警還原](./docs/commands/zh-TW/alert-restore.md)。

開發者前言：

這個工具來自我自己在 Grafana 專案裡反覆遇到的幾種情境：

1. Dashboard 常常先在 Lab 或本機 Grafana 開發，完成後還需要匯出到其他環境重複使用。
2. Dashboard 的修改方式不一定只在 Grafana Web UI 裡完成，有時也會由 AI Agent 直接修改本地 Grafana JSON。
3. 客戶環境裡有許多 Dashboard 需要匯出、調整後再匯入；比較安全的做法，是先匯入到本機開發環境確認。
4. 維運時常需要盤點 Dashboard 使用了哪些 Data Source，也需要了解目前有哪些 user、team、帳號群組與權限設定。

Grafana 本身對 Dashboard Developer、SRE 或內部使用者來說，還沒有把這些流程整理成一個方便操作的工具。`grafana-state-kit` 就是為了用 `grafana-util` CLI 補上這段日常維運與開發流程而做的。

## 採用前後對照

| 採用前 | 採用後 |
| :--- | :--- |
| live 檢查、本地 JSON 修改、dashboard 匯出與套用步驟分散在不同腳本或 UI 操作裡。 | 先跑 `grafana-util status live`，檢查 workspace，再跑 `grafana-util workspace preview`，審查後才套用。 |
| Dashboard 相依性審查需要手動打開 panel 和 data source 設定。 | 用 `grafana-util dashboard dependencies --input-dir ./dashboards/raw --input-format raw --output-format text` 產生可審查的相依性報告。 |

常見用途：

| 你想做什麼 | 先從這裡開始 |
| :--- | :--- |
| 檢查已儲存的 profile 和 Grafana 健康狀態 | `grafana-util config profile validate --live` |
| 保存可重複使用的連線設定 | `grafana-util config profile add ...` |
| 匯出或審查 dashboards | `grafana-util dashboard export`、live review 用 `grafana-util dashboard summary`，本地/匯出審查用 `grafana-util dashboard dependencies` |
| 一次預覽多種資源 | `grafana-util workspace preview` 可加 `--save-plan plan.json`。自動化流程另見 `workspace ci`。 |
| 處理 alerts 或 route 預覽 | `grafana-util alert plan --desired-dir ./alerts/desired` 或 `alert preview-route` |
| 管理 user、team、org 與 service accounts | `grafana-util access ...` |

CLI 主要圍繞這幾個指令家族：`status`、`workspace`、`dashboard`、`datasource`、`alert`、`access`、`config profile`。工作流程脈絡請看 handbook，精確語法請看 command reference。

## Grafana 版本支援

`grafana-util` 支援 Grafana **12.0+**。相容性矩陣涵蓋 Grafana 12.0 下限、目前已發布的 Grafana 12，以及目前已發布的 Grafana 13。只有 HTTP `404` 才表示支援版本中可選 API 不可用；驗證、授權、格式錯誤回應與伺服器錯誤仍會明確回報為錯誤。

支援的 Grafana 面向：

| 面向 | 目前涵蓋 | 建議先跑 |
| :--- | :--- | :--- |
| Dashboards | 瀏覽、列表、匯出/匯入、比對、審查、修補、發布、歷史版本、相依性分析、政策檢查、面板轉換成不同環境再次匯入支援。 | `grafana-util dashboard browse` |
| Datasources | 盤點、匯出/匯入、比對、建立/修改/刪除、密鑰感知復原、類型探索。 | `grafana-util datasource list` |
| Alerting | 規則、contact points、mute timings、templates、notification routes、審查計畫、套用流程、route 預覽。 | `grafana-util alert plan --desired-dir ./alerts/desired` |
| Access | org、user、team、service accounts、service-account tokens、匯出/匯入、比對、刪除前審查。 | `grafana-util access user list` |
| Status 與 workspace | live readiness、資源盤點、本地 workspace scan/test/preview/package/apply、適合 CI 的檢查。 | `grafana-util status live` |
| Profiles 與 secrets | repo-local 連線 profiles、直接旗標、環境變數驗證、互動輸入、支援的認證密鑰不同方式儲存。 | `grafana-util config profile add --help` |

---

## 安裝

安裝最新版本：

```bash
# 執行這個範例指令。
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | sh
```

安裝最新版本，並替目前 shell 寫入 completion：

```bash
# 執行這個範例指令。
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | INSTALL_COMPLETION=auto sh
```

互動安裝，依提示選擇安裝目錄與是否啟用 shell completion：

```bash
# 執行這個範例指令。
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | sh -s -- --interactive
```

指定安裝版本：

```bash
# 執行這個範例指令。
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/v0.14.0/scripts/install.sh | VERSION=0.14.0 sh
```

安裝到自訂目錄：

```bash
# 執行這個範例指令。
curl -sSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh | BIN_DIR="$HOME/.local/bin" sh
```

查看本地 installer 說明：

```bash
sh ./scripts/install.sh --help
```

用同一套 installer 流程安裝並驗證目前 local 環境 checkout 進行 build：

```bash
# 執行這個範例指令。
make install-local-interactive
```

- **Releases**：[GitHub releases](https://github.com/kenduest-brobridge/grafana-state-kit/releases)
- **最新與固定版本**：`VERSION=latest` 會跟著 repository 當下最新 published 的 GitHub release；若需要固定 installer 與固定 asset 版本，請直接抓同一個 release tag 路徑下的 `scripts/install.sh`
- **執行檔**：提供 `linux-amd64` 與 `macos-arm64`
- **預設路徑**：優先 `/usr/local/bin`，否則改用 `$HOME/.local/bin`
- **Completion**：設定 `INSTALL_COMPLETION=auto`、`INSTALL_COMPLETION=bash` 或 `INSTALL_COMPLETION=zsh`，即可用下載後的 binary 產生並安裝 completion
- **互動安裝**：pipe 後使用 `sh -s -- --interactive`，即可依提示選擇安裝目錄與 completion 設定；Zsh 安裝也可以協助更新 `~/.zshrc`，讓 `~/.zfunc` 在 `compinit` 前載入
- **本地安裝測試**：使用 `make install-local` 或 `make install-local-interactive`，可用 `scripts/install.sh` 安裝目前 checkout build

Shell completion：

```bash
# Bash
mkdir -p ~/.local/share/bash-completion/completions
grafana-util completion bash > ~/.local/share/bash-completion/completions/grafana-util
```

```zsh
# Zsh
mkdir -p ~/.zfunc
grafana-util completion zsh > ~/.zfunc/_grafana-util
```

Zsh 請確認 `~/.zfunc` 已經在 `compinit` 之前放進 `fpath`。互動安裝可以替你把這段設定加到 `~/.zshrc`，並清掉過期的 `.zcompdump*` completion cache。

---

## 第一次執行

三步完成第一次工作階段：

```bash
# 1. 先確認 CLI 已安裝。
grafana-util --version
```

```bash
# 2. 先跑一個唯讀 live 檢查。
grafana-util status live \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

```bash
# 3. 另外設定 GRAFANA_PASSWORD，profile 只保存變數名稱。
grafana-util config profile add dev \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --password-env GRAFANA_PASSWORD
```

接下來：

- 看完整流程：[新手快速入門](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-new-user.html)
- 查精確語法：[指令參考](https://kenduest-brobridge.github.io/grafana-state-kit/commands/zh-TW/index.html)

---

## 範例指令

確認 Grafana 是否可連線：

```bash
# 執行這個範例指令。
grafana-util status live --profile prod --output-format interactive
```

保存可重複使用的連線 profile：

```bash
# 執行這個範例指令。
grafana-util config profile add prod \
  --url http://grafana.example:3000 \
  --basic-user admin \
  --password-env GRAFANA_PASSWORD
```

匯出 dashboards：

```bash
# 執行這個範例指令。
grafana-util dashboard export --profile prod --output-dir ./backup --overwrite
```

以指定 profile 的連線組態列出 dashboards：

```bash
# 執行這個範例指令。
grafana-util dashboard list --profile prod
```

列出 datasources：

```bash
# 執行這個範例指令。
grafana-util datasource list --profile prod
```

查某個 command family 的精確語法：

```bash
# 列出公開命令路徑。
grafana-util --help-flat
# 查看面板操作。
grafana-util dashboard --help
# 還原前確認匯入參數。
grafana-util dashboard import --help
# 查看連線設定管理命令。
grafana-util config profile --help
```

---

## 文件

手冊用來看流程脈絡；指令參考用來查精確語法。

- [官方文件站](https://kenduest-brobridge.github.io/grafana-state-kit/)
- 第一次設定：[開始使用](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/getting-started.html) 與 [新手快速入門](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-new-user.html)
- 日常維運流程：[維運導引手冊](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/index.html) 與 [SRE / 維運角色導讀](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-sre-ops.html)
- 查精確指令語法：[指令參考](https://kenduest-brobridge.github.io/grafana-state-kit/commands/zh-TW/index.html) 與 `grafana-util --help`
- [疑難排解](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/troubleshooting.html)

版本庫內維護文件：

- **本地 HTML 文件入口**：[docs/html/index.html](./docs/html/index.html)
- **維護者文件**：[docs/DEVELOPER.md](./docs/DEVELOPER.md)
- **Manpage source**：[docs/man/grafana-util.1](./docs/man/grafana-util.1)

依角色開始：

- [新使用者](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-new-user.html)
- [SRE / 維運人員](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-sre-ops.html)
- [自動化 / CI 維護者](https://kenduest-brobridge.github.io/grafana-state-kit/handbook/zh-TW/role-automation-ci.html)
- **維護者 / 開發者**：[docs/DEVELOPER.md](./docs/DEVELOPER.md)

---

## 開發狀態

此專案仍在積極開發中。CLI 路徑、help 輸出、範例與文件結構可能會有異動。指令介面請以 command reference 和 `--help` 輸出為準。

---

## 貢獻

若要看開發環境設定與 maintainer 指南，請直接使用 [docs/DEVELOPER.md](./docs/DEVELOPER.md)。
