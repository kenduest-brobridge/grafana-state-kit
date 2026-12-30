# `grafana-util access org`

匯入預設只預覽。請用 `--overwrite --dry-run` 核對變更，移除 `--dry-run` 就會直接寫入。只加 `--yes` 會報錯並停止。

## 目的

列出 live 或本機的 Grafana org、建立、修改、匯出、匯入、比對或刪除 Grafana org。

## 使用時機

- 檢視 org 清單與 org 使用者。
- 從 live Grafana 或本機匯出套件中檢視 org。
- 建立新 org 或重新命名既有 org。
- 在環境之間匯出或匯入 org 套件。
- 以 id 或精確名稱刪除 org。

## 採用前後對照

- **採用前**：org 管理常常先從一次性的管理員點擊流程或只適用單一環境的腳本開始。
- **採用後**：同一個命名空間就能處理 inventory、重新命名、匯出／匯入與刪除，而且可以重複使用管理員認證。

## 成功判準

- org 名稱與 id 在 inventory 與變更流程中都保持精確
- 匯出與匯入套件可在環境搬移時重複使用
- 高權限操作都綁定到明確的 admin-backed profile，而不是臨時 token

## 失敗時先檢查

- 如果建立、重新命名、匯出、匯入或刪除失敗，先確認選到的 profile 具備必要的管理員權限
- 如果以名稱查詢卻對到錯的 org，先核對精確的 org id 或精確名稱，再重試
- 如果套件匯出或匯入看起來不完整，先確認目標環境是否選對

## 覆寫與備份

匯出時，`--overwrite` 只取代本機檔案。匯入時，它會直接寫入 Grafana。覆寫前，CLI 會把符合的既有記錄存入輸入目錄旁的私人備份目錄 `before-*`，檔名為 `orgs.json`。可用 `--backup-dir NEW` 指定輸入目錄外尚未存在的目錄。

用 `--overwrite --dry-run --json` 儲存預計異動和指紋。文字預覽也會將指紋印在 stderr。

```bash
# 預覽組織的變更。
grafana-util access org import --profile admin --input-dir ./access-orgs --overwrite --dry-run
```

若已確認要直接寫入，可省略預覽檔和指紋檢查。

```bash
# 立即寫入組織的變更。
grafana-util access org import --profile admin --input-dir ./access-orgs --overwrite
```

## 復原組織狀態

可用 `--if-match @org-preview.json` 指定預覽檔。若輸入或目標變動使指紋失效，請核對差異後重新預覽。重新匯入備份時，原目標與識別資料都必須相符。復原不會刪除新增的組織。新增的組織成員也會保留。

請將 `./before` 換成實際備份目錄。`diff` 會列出備份範圍外的線上資料（`extra-live`），重新匯入會保留這些資料。

```bash
# 比對線上組織與備份的差異。
grafana-util access org diff --profile admin --diff-dir ./before
```

```bash
# 預覽組織的還原結果。
grafana-util access org import --input-dir ./before --profile admin --overwrite --dry-run --json > org-preview.json
# 先核對預覽再寫入。
grafana-util access org import --input-dir ./before --profile admin --overwrite --if-match @org-preview.json
```

## 主要旗標

- `list`: `--input-dir`, `--org-id`, `--name`, `--query`, `--with-users`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `add`: `--name`, `--json`
- `modify`: `--org-id`, `--name`, `--set-name`, `--json`
- `export` 與 `diff`: `--org-id`, `--name`, `--output-dir` 或 `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`, `--with-users`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--json`
- `delete`: `--org-id`, `--name`, `--prompt`, `--yes`, `--json`

## 說明

- 只要 profile 具備必要管理員權限，就可優先用 `--profile` 做可重複的 org inventory。
- org 管理面通常比窄權限 API token 更廣。建立、重新命名、匯出、匯入與刪除流程，較建議使用 Basic auth 或管理員憑證支援的 profile。
- 當 org bundle 包含 users 時，import dry-run 會查詢 live org users，讓 role plan 反映目標環境。Externally synced user 的 role 變更會在 apply 前標示為 blocked。
- 如果沒有指定 `--output-dir`，`access org export` 會寫到 profile artifact workspace 的 `access/orgs/`。新匯出建議用 `--run timestamp`，需要固定 run 名稱時用 `--run-id <name>`。後續本機讀取、匯入與比對都可用 `--local`、`--run latest` 或 `--run-id <name>`。

## 範例

```bash
# 在重新命名或搬移前，先確認 org inventory。
grafana-util access org list --profile prod --output-format text
```

```bash
# 先看本機存好的 org 套件。
grafana-util access org list --input-dir ./access-orgs --output-format table
```

```bash
# 使用時間戳 run id，將 org inventory 匯出到 profile artifact workspace。
grafana-util access org export --profile prod --run timestamp --with-users --overwrite
```

```bash
# 從最新的 profile artifact workspace org run 做 dry-run import。
grafana-util access org import --profile prod --local --overwrite --dry-run
```

```bash
# 確認目前 org 名稱後，重新命名這個 org。
grafana-util access org modify --url http://localhost:3000 --basic-user admin --basic-password admin --name platform --set-name platform-core --json
```

```bash
# 在正式刪除前，先看清楚這個 org 的資訊。
grafana-util access org list --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --json
```

```bash
# 只在確認精確名稱後，才刪除這個 org。
grafana-util access org delete --url http://localhost:3000 --basic-user admin --basic-password admin --name platform --yes
```

```bash
# 在終端機中選一個 org、確認目標，然後刪除。
grafana-util access org delete --url http://localhost:3000 --basic-user admin --basic-password admin --prompt
```

## 相關命令

- [access](./access.md)
- [access user](./access-user.md)
- [access team](./access-team.md)
