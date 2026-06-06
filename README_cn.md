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
遇到问题可以查看 [doc/faq_cn.md](doc/faq_cn.md) 常见问题解答。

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

可通过 `[[sources]]` 定义自定义来源模板，避免重复配置——详情见 [doc/config-file_cn.md](doc/config-file_cn.md#自定义来源)。

## 支持的数据源类型

| 类型                  | 说明                                            |
| --------------------- | ----------------------------------------------- |
| `github-release`      | GitHub 最新 Release（tag 或 title）             |
| `github-repo`         | 仓库分支的最新 commit SHA                       |
| `github-tag`          | GitHub 仓库的最新 git tag                       |
| `webpage-tag`         | CSS 选择器匹配元素的文本内容                    |
| `webpage-script`      | 从网页获取 JS 文件并从脚本内容中提取版本        |
| `webpage-text`        | 整个页面的正则匹配                              |
| `fixed-link`          | HEAD 请求（文件名或时间戳策略）                 |
| `external-command`    | 执行外部命令并解析 stdout                       |
| `json`                | 从 URL 获取 JSON 并提取值                       |
| `sourceforge-release` | SourceForge 最新发布版本（`best_release.json`） |
| `winget`              | Windows 包管理器缓存                            |

## 命令

完整命令参考（`init`、`check`、`list`、`show`、`refresh`、`repo`）请参见 [doc/commands_cn.md](doc/commands_cn.md)。

## 工具

### fetch_json.py

一个 Python 3 脚本，用于从 URL 获取 JSON 并使用点分隔路径提取值。作为编写 `external-command`
数据源的示例脚本提供。

> **提示：** 如需同样的功能，推荐使用内置的 [`json`](#支持的数据源类型) 来源类型——无需 Python 环境。
> 详情见 [doc/config-file_cn.md](doc/config-file_cn.md#json)。

```bash
python3 tools/scripts/fetch_json.py [options] <url> <json-path>
```

支持 `--method`、`--data`、`-H/--headers`、`--no-browser-ua` 等选项。详情见 `tools/scripts/README.md`。

路径支持字典键和数字数组索引：

```bash
# 从 GitHub release API 响应中提取 tag_name
python3 tools/scripts/fetch_json.py \
  https://api.github.com/repos/owner/repo/releases/latest \
  tag_name

# 数组索引后再取键
python3 tools/scripts/fetch_json.py \
  https://api.github.com/repos/owner/repo/releases \
  0.tag_name

# 提取深层嵌套字段
python3 tools/scripts/fetch_json.py \
  https://example.com/api/version.json \
  data.results.0.version
```

本仓库在 `tools/scripts/` 下提供了现成的脚本。将脚本复制（或符号链接）
到你的数据目录的 `scripts/` 文件夹下，然后在 `repo.toml` 中配置：

```toml
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/wofr06/lessmsi/releases/latest"
arg3 = "tag_name"
version-regex = 'v(?P<version>.+)'
```

### selector-extractor

一个可视化 CSS 选择器提取工具。用 Electron 构建，可从静态 HTML 页面中通过点击元素来生成
CSS 选择器，兼容 Rust `scraper` crate。

```bash
cd tools/selector-extractor
npm install
npm start
```

功能：

- 输入 URL 或打开本地 HTML 文件（通过 Node.js 获取，不执行任何 JS — 只拿服务端原始 HTML）
- 语法高亮的源码视图中点击任意元素，自动生成 CSS 选择器
- 按标签名、属性或文本内容搜索，支持键盘导航（Enter / Shift+Enter）
- 侧栏宽度可拖拽调整，中英文切换
- 用于编写 `repo.toml` 中 `webpage-tag` 数据源的选择器

## 工作原理

工作流程概述请参见 [doc/commands_cn.md](doc/commands_cn.md#工作原理)。
