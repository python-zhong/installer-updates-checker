# 命令参考

## 全局参数

以下参数必须放在子命令**之前**：

| 参数 | 说明 |
|------|------|
| `--color <MODE>` | 颜色模式：`auto`、`always`、`never`（默认：`auto`） |
| `--data-dir <PATH>` | 指定实例数据目录 |

## `init` — 初始化实例

在实例目录中创建一个模板 `repo.toml`（默认为当前目录）。

```bash
# 在当前目录创建 repo.toml
instckr init

# 在指定目录创建 repo.toml
instckr --data-dir /path/to/instance init
```

生成的文件包含注释掉的示例，帮助你快速上手配置。

> **注意：** 大部分命令（`check`、`list`、`show`、`refresh`）在 `repo.toml` 不存在时会报错。请先运行 `init` 创建配置文件。

## `check` — 检查更新

查询所有配置的数据源，将结果写入 `current.db`。

```bash
instckr check
instckr check -q
instckr check --include-ids "7zip.7zip,vlc.vlc"
instckr check --exclude-ids "7zip.7zip"
instckr check --retry 3
```

| 参数 | 说明 |
|------|------|
| `-q`, `--quiet` | 隐藏每个源的检查输出 |
| `--include-ids <IDS>` | 逗号分隔的完整软件 ID 白名单（精确匹配，不区分大小写） |
| `--exclude-ids <IDS>` | 逗号分隔的完整软件 ID 黑名单，优先级高于 `--include-ids`（精确匹配，不区分大小写） |
| `--retry <N>` | 失败时最多重试 N 次 |

## `list` — 列出已配置的软件

列出所有已配置的软件，通过比较 `current.db` 和 `local.db` 显示更新状态。

```bash
instckr list
instckr list --format json
instckr list --include-id "7zip.7zip"
instckr list --include-name "7-Zip"
```

| 参数 | 说明 |
|------|------|
| `--format <FORMAT>` | 输出格式：`table`（默认）或 `json` |
| `--include-id <ID>` | 按软件 id 过滤（子串匹配，不区分大小写） |
| `--include-name <NAME>` | 按软件名称过滤（子串匹配，不区分大小写） |

> `--include-id` 和 `--include-name` 互斥。两者均为子串匹配，例如 `--include-id "7zip"` 可匹配 `7zip.7zip`。

## `show` — 查看软件详情

按 id 显示单个软件的每个数据源的详细信息。

```bash
instckr show 7zip.7zip
instckr show 7zip.7zip --format json
```

| 参数 | 说明 |
|------|------|
| `--format <FORMAT>` | 输出格式：`text`（默认）或 `json` |

## `refresh` — 确认当前版本

将 `current.db` 的条目复制到 `local.db`，确认当前版本为已采纳的新基线。

```bash
instckr refresh
```

## 工作原理

1. `check` 查询所有配置的数据源，将结果写入 `current.db`
2. `refresh` 将 `current.db` 的条目复制到 `local.db`（确认当前版本为已采纳的新基线）
3. `list` 比较 `current.db` 与 `local.db`，显示哪些软件有可用的更新
4. `show` 显示单个软件每个数据源的详细信息

每个软件可定义多个 **channel**（如 `stable`、`beta`），数据源配置在 software 级别和 channel 级别合并，灵活覆盖。
