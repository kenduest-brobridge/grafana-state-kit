# grafana-state-kit
### 用命令列管理 Grafana 儀表板、資料來源、告警與權限

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/release/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)

[English](./README.md) | 繁體中文

**用 `grafana-util` 備份 Grafana 面板、比對差異、還原舊版本。** 這套 Rust 命令列工具支援 Grafana **12.0+**，也能管理資料來源、告警與存取權限。

需要先審查再批次執行（review-first）時，可使用 [workspace 預覽](docs/commands/zh-TW/workspace-preview.md) 與 [workspace 套用](docs/commands/zh-TW/workspace-apply.md)。

## 安裝

Linux x86-64 或 Apple 晶片 Mac 可使用以下指令安裝 [GitHub 最新正式版](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)。

```bash
# 下載並執行安裝程式。
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh -o install-grafana-util.sh &&
  sh install-grafana-util.sh
```

安裝程式會優先使用可寫入的 `/usr/local/bin`，否則使用 `$HOME/.local/bin`。依提示設定 PATH 後，執行 `grafana-util --version`。RPM、指定版本與指令補全請看[安裝說明](docs/user-guide/zh-TW/getting-started.md)。

## 備份與比對面板

換成自己的 Grafana 網址，先在 shell 設定 `GRAFANA_API_TOKEN`。設定檔只記錄環境變數名稱。每次備份請用新目錄，妥善保管匯出檔案。

```bash
# 首次使用時儲存連線設定。
grafana-util config profile add dev --url https://grafana.example.com --token-env GRAFANA_API_TOKEN
# 確認伺服器可連線。
grafana-util config profile validate --profile dev --live
# 匯出此帳號能讀取的面板。
grafana-util dashboard export --profile dev --output-dir ./dashboards
# 比對 Classic 備份與 Grafana 現況。
grafana-util dashboard diff --input-dir ./dashboards/raw --profile dev
# 預覽匯入，不寫入 Grafana。
grafana-util dashboard import --input-dir ./dashboards/raw --profile dev --dry-run
```

## 採用前後對照

**寫入前先看 `grafana-util dashboard import --help`。** 安裝程式下載已發布的版本，下表列出本分支和舊版的操作差異。

| 操作 | v0.14.0 | 本分支 |
| --- | --- | --- |
| 預覽匯入 | 必須加 `--dry-run` | 預設預覽 |
| 預覽覆寫 | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| 還原現有面板 | 使用備份目錄預覽匯入 | 用 `grafana-util dashboard restore ./before --profile dev` 預覽 |

本分支的 **`dashboard import --overwrite` 會直接寫入**，請先確認目標。還原時將 `./before` 換成覆寫前的實際備份路徑，核對預覽後加 `--yes` 執行。還原會略過已不存在的面板，可用 [`--missing-only` 匯入](docs/commands/zh-TW/dashboard-import.md) 補回。

## 文件

- [面板備份與搬移](docs/user-guide/zh-TW/dashboard.md) · [還原](docs/commands/zh-TW/dashboard-restore.md) · [疑難排解](docs/user-guide/zh-TW/troubleshooting.md)
- [資料來源](docs/commands/zh-TW/datasource.md) · [告警](docs/commands/zh-TW/alert-import.md) · [存取權限](docs/commands/zh-TW/access.md) · [連線設定](docs/commands/zh-TW/profile.md)
- [操作手冊](docs/user-guide/zh-TW/index.md) · [指令參考](docs/commands/zh-TW/index.md) · [線上文件](https://kenduest-brobridge.github.io/grafana-state-kit/) · [開發說明](docs/DEVELOPER.md)
