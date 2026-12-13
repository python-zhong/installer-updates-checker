# Installer Updates Checker

[English](README.md)

> [!WARNING]
> 这个项目已不再维护，请考虑使用其他替代项目。

一个 CLI 工具，用于检查软件安装程序的更新。支持多种数据源（GitHub Release、网页、WinGet 等），
结果缓存在 SQLite 数据库中，支持离线查阅和增量检查。可为软件、频道、自定义源和
来源实例添加用户可编辑的描述。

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

编译后的 CLI 二进制文件为 `instckr`（位于 `target/release/`）。

### 桌面 GUI（Tauri）

本仓库还附带一个 **Tauri 桌面应用**，提供图形界面来管理配置、运行检查和浏览结果。

**前置要求：** [Rust](https://rustup.rs/) 和 [Node.js](https://nodejs.org/)。

```bash
# 安装前端依赖
npm install

# 开发模式（热重载）
npm run tauri dev

# 生产构建
npx tauri build
```

GUI 二进制文件名为 `Installer Updates Checker GUI`（位于
`target/release/` 或系统特定的打包输出目录）。

**GUI 包含的功能：**

- **仪表盘** — 列出所有已配置软件及更新状态（比较 `current.db` 与 `local.db`），
  每个频道的每种来源单独一行。运行检查、确认刷新、搜索和过滤结果；点击某行查看该软件与频道的详情。
- **管理仓库** — `repo.toml` 的完整可视化编辑器：添加、编辑、删除软件、频道、
  数据源（带类型参数编辑）、自定义源模板（含参数和条件参数）以及仓库级默认配置。
- **选择器提取** — 获取任意页面的原始服务端 HTML（不执行 JS），或打开本地 HTML 文件，
  在语法高亮的源码视图中点击元素，生成兼容 `scraper` 的 CSS 选择器，用于 `webpage-tag`
  数据源。支持按标签名/属性/文本搜索和键盘导航、侧栏宽度拖拽、中英文切换。
- **配置编辑器** — 使用 Monaco 编辑器直接编辑 `repo.toml`，支持语法高亮和内建校验。
- **国际化** — 支持简体中文和英文界面，可随时切换。
- 深色/浅色主题、自定义等宽字体、窗口状态持久化（大小和位置）以及启动行为配置
  （恢复上次目录或始终打开默认目录）。

## 配置

在当前目录下创建 `repo.toml` 文件（或使用 `--data-dir` / `INSTUPD_DATA_DIR` 环境变量指定）。
详细配置说明请参考 [doc/config-file_cn.md](doc/config-file_cn.md)。
遇到问题可以查看 [doc/faq_cn.md](doc/faq_cn.md) 常见问题解答。

```toml
[[softwares]]
id = "7zip.7zip"
name = "7-Zip"
description = "文件压缩工具"

[softwares.sources.winget]
winget-id = "7zip.7zip"

[[softwares.channels]]
name = "stable"
description = "稳定版"

[[softwares.channels.sources.github-release.download]]
url = "7z{version}-x64.exe"
prefix-type = "release-download"
description = "安装包"
```

可通过 `[[sources]]` 定义自定义来源模板，避免重复配置——详情见 [doc/config-file_cn.md](doc/config-file_cn.md#自定义来源)。

## 支持的数据源类型

| 类型                  | 说明                                            |
| --------------------- | ----------------------------------------------- |
| `external-command`    | 执行外部命令并解析 stdout                       |
| `fixed-link`          | HEAD 请求（文件名或时间戳策略）                 |
| `github-release`      | GitHub 最新 Release（tag 或 title）             |
| `github-repo`         | 仓库分支的最新 commit SHA                       |
| `github-tag`          | GitHub 仓库的最新 git tag                       |
| `gitcode-release`     | GitCode 最新 Release（tag 或 title）            |
| `gitcode-repo`        | 仓库分支的最新 commit SHA（GitCode）            |
| `gitcode-tag`         | GitCode 仓库的最新 git tag                      |
| `json`                | 从 URL 获取 JSON 并提取值                       |
| `sourceforge-release` | SourceForge 最新发布版本（`best_release.json`） |
| `webpage-script`      | 从网页获取 JS 文件并从脚本内容中提取版本        |
| `webpage-tag`         | CSS 选择器匹配元素的文本内容                    |
| `webpage-text`        | 整个页面的正则匹配                              |
| `winget`              | Windows 包管理器缓存                            |

## 命令

完整命令参考（`init`、`check`、`list`、`show`、`refresh`、`repo`、`validate`）请参见 [doc/commands_cn.md](doc/commands_cn.md)。

## 工具脚本

`external-command` 数据源的辅助脚本集中在
[`tools/scripts/`](tools/scripts/README_cn.md) 目录下。将其复制到数据目录的
`scripts/` 文件夹即可在 `repo.toml` 中使用。

- **`fetch_json.py`** — 从 URL 获取 JSON 并使用点分隔路径提取值。
  支持 `--method`、`--data`、`-H/--headers`。
  如需同样功能且不想依赖 Python，可改用内置的 [`json`](#支持的数据源类型) 来源。

## 工作原理

工作流程概述请参见 [doc/commands_cn.md](doc/commands_cn.md#工作原理)。

## 项目结构

Rust 代码由四个 crate 组成的 workspace 构成。`instckr-core` 是库：所有共用行为都在其中，
且不直接向终端输出。各前端只是薄壳，负责解析输入、调用 core API、渲染结果。

| Crate                  | 职责                                                           |
| ---------------------- | -------------------------------------------------------------- |
| `src/crates/core`      | 库：配置、数据源、check/refresh 流程、数据库、`repo.toml` 编辑 |
| `src/crates/cli`       | `instckr` CLI：参数解析与终端输出                              |
| `src/crates/tauri-gui` | Tauri 桌面 GUI：Tauri 命令与对话框，调用 core API              |
| `src/crates/macros`    | 数据源参数元数据所用的 `#[derive(Param)]`                      |
