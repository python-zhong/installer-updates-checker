# Installer Updates Checker

[English](README.md)

一个 CLI 工具，用于检查软件安装程序的更新。支持多种数据源（GitHub Release、网页、WinGet 等），
结果缓存在 SQLite 数据库中，支持离线查阅和增量检查。

## 快速开始

```bash
# 检查所有已配置软件的更新
instckr check

# 列出已配置的软件
instckr list

# 查看指定软件的详细信息
instckr show 7zip.7zip

# 只检查特定软件（逗号分隔的 id 列表）
instckr check --include-ids "7zip.7zip,vlc.vlc"

# 将 current.db 同步到 local.db（确认当前版本为已采纳版本）
instckr refresh
```

## 安装

```bash
cargo build --release
```

编译后的二进制文件为 `instckr`（位于 `target/release/`）。

## 配置

在当前目录下创建 `repo.toml` 文件（或使用 `--data-dir` / `INSTUPD_DATA_DIR` 环境变量指定）。
详细配置说明请参考 [doc/config-file_cn.md](doc/config-file_cn.md)。

```toml
[[softwares]]
id = "7zip.7zip"
name = "7-Zip"

[[softwares.sources]]
source = "winget"
[softwares.sources.params]
winget-id = "7zip.7zip"

[[softwares.channels]]
name = "stable"
```

## 支持的数据源类型

| 类型 | 说明 |
|------|------|
| `github-release` | GitHub 最新 Release（tag 或 title） |
| `github-repo`    | 仓库分支的最新 commit SHA |
| `webpage-tag`    | CSS 选择器匹配元素的文本内容 |
| `webpage-text`   | 整个页面的正则匹配 |
| `fixed-link`     | HEAD 请求（文件名或时间戳策略） |
| `external-command` | 执行外部命令并解析 stdout |
| `winget`         | Windows 包管理器缓存 |

## 命令

| 命令 | 说明 |
|------|------|
| `check`   | 查询所有数据源，结果写入 `current.db` |
| `list`    | 列出已配置的软件（表格或 JSON 格式） |
| `show`    | 按 id 显示单个软件的详细信息 |
| `refresh` | 将 `current.db` 条目复制到 `local.db` |

### 全局参数

| 参数 | 说明 |
|------|------|
| `--color <MODE>` | 颜色模式：`auto`、`always`、`never`（默认：`auto`） |
| `--data-dir <PATH>` | 指定数据目录 |

### Check 选项

| 参数 | 说明 |
|------|------|
| `-q`, `--quiet` | 隐藏每个源的检查输出 |
| `--include-ids <IDS>` | 逗号分隔的软件 id 白名单 |
| `--exclude-ids <IDS>` | 逗号分隔的软件 id 黑名单 |
| `--retry <N>` | 失败时最多重试 N 次 |

## 工作原理

1. `check` 查询所有配置的数据源，将结果写入 `current.db`
2. `refresh` 将 `current.db` 的条目复制到 `local.db`（确认当前版本为已采纳的新基线）
3. `list` 比较 `current.db` 与 `local.db`，显示哪些软件有可用的更新
4. `show` 显示单个软件每个数据源的详细信息

每个软件可定义多个 **channel**（如 `stable`、`beta`），数据源配置在 software 级别和
channel 级别合并，灵活覆盖。
