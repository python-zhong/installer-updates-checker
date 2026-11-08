# repo.toml 配置文件

配置文件位于实例目录，文件名为 `repo.toml`。实例目录默认为当前工作目录，可通过 CLI `--data-dir` 或环境变量 `INSTUPD_DATA_DIR` 改变。

## 顶层结构

```toml
[config]         # 仓库级默认参数（可选）
[[sources]]      # 自定义来源定义（可选）
[[softwares]]    # 软件定义（至少一个）
```

## 软件定义 `[[softwares]]`

```toml
[[softwares]]
id = "7zip.7zip"            # 唯一标识符
name = "7-Zip"              # 显示名称
description = "File archiver"  # 用户可编辑的描述（可选）

# 软件级别的来源配置（会被 channel 继承和覆盖）
[softwares.sources.github-release]
repo = "ip7z/7zip"          # 来源参数（来源类型作为表键）

# 频道列表
[[softwares.channels]]
name = "stable"             # 频道名
description = "Stable releases"  # 频道描述（可选）
```

可选的 `description` 字段用于为软件、频道和来源实例添加人类可读的注释，在 CLI `show` 命令和 GUI Dashboard 中显示。描述可通过 CLI `repo` 子命令或 GUI Manage Repository 编辑器修改。

---

## Description 字段 `description`

`description` 是可选、用户可编辑的字符串字段，可出现在**五**个位置：

| 位置                   | TOML 路径                                              | 示例                                   |
| ---------------------- | ------------------------------------------------------ | -------------------------------------- |
| 软件                   | `[[softwares]].description`                            | `description = "File archiver"`        |
| 频道                   | `[[softwares.channels]].description`                   | `description = "Stable releases"`      |
| 自定义源模板           | `[[sources]].description`                              | `description = "我的自定义 GitHub 源"` |
| 自定义源参数定义 (arg) | `[[sources.args]].description`                         | `description = "目标项目名"`           |
| 来源实例               | `[...sources.<kind>].description`（params 内的保留键） | `description = "Tags page"`            |

描述可通过以下方式**查看**：

- CLI `show <id>` 命令（文本和 JSON 输出）
- GUI Dashboard — 点击任意行打开该软件与频道的只读详情 modal（频道可在弹窗内通过下拉框切换；继承自软件级的源会标注）

描述可通过以下方式**编辑**：

- CLI `repo` 子命令（`software add/modify`、`channel add/modify`、`custom-source add/modify`、`custom-source args add/modify`）
- GUI Manage Repository 编辑器（所有 Add/Edit 对话框）

---

## 下载地址 `[[...download]]`

每个来源可定义**下载条目**——包含 URL 和可选描述，在 `check` 运行后计算并存入数据库。
可在 `show` 命令或 GUI Dashboard 详情 modal 中查看。

三种条目类型（互斥——每个条目只能选择一种）：

| 类型 | 键名      | 说明                                             |
| ---- | --------- | ------------------------------------------------ |
| 模板 | `url`     | `{key}` 占位符，从 version/params/metadata 扩展  |
| 原始 | `url-raw` | 字面 URL，不做扩展                               |
| Glob | `glob`    | Glob 模式，匹配 github-release 的 release assets |

```toml
[softwares.channels.sources.github-release]
repo = "owner/repo"

# 带前缀的模板 URL
[[softwares.channels.sources.github-release.download]]
url = "program-{version}-x64.exe"
prefix-type = "release-download"
description = "安装包"

# 原始 URL
[[softwares.channels.sources.github-release.download]]
url-raw = "https://mirror.example.com/program-latest.exe"
description = "镜像"

# Glob 匹配（仅 github-release）
[[softwares.channels.sources.github-release.download]]
glob = "*-x64.zip"
description = "便携版 ZIP"
```

无描述的单个模板 URL 简写：

```toml
download-url = "https://example.com/file-{version}.exe"
```

### 模板变量

| 语法               | 含义                                               |
| ------------------ | -------------------------------------------------- |
| `{version}`        | 检测到的版本字符串                                 |
| `{<key>}`          | 来源参数或 metadata 键（metadata 优先于 params）   |
| `{json:<path>}`    | 按点分隔路径导航 JSON 响应（json 来源）            |
| `{re:<pattern>}`   | 对原始内容应用正则，提取 `value` 命名组            |
| `{sel:<css>}`      | 对页面 HTML 执行 CSS 选择器，取文本（webpage-tag） |
| `{sel:<css>@attr}` | 对页面 HTML 执行 CSS 选择器，取属性值              |

### 前缀快捷方式

`prefix-type` 预计算常用 URL 前缀，只需写文件名部分：

| prefix-type        | 预计算的 URL 基址                        | 可用来源                        |
| ------------------ | ---------------------------------------- | ------------------------------- |
| `release-download` | `…/releases/download/{tag}`              | github-release, gitcode-release |
| `tag-archive`      | `…/archive/refs/tags/{tag}`              | github-tag                      |
| `tag-archive`      | `…/releases/download/{tag}`              | gitcode-tag                     |
| `commit-archive`   | `…/archive/{sha}`                        | github-repo, gitcode-repo       |
| `repo-raw`         | `…/raw/refs/tags/{tag}` 或 `…/raw/{sha}` | github-release/tag/repo         |
| `repo-raw`         | `…/raw/{ref}` (tag 或 sha)               | gitcode-release/tag/repo        |
| `repo-raw-branch`  | `…/raw/refs/heads/{branch}`              | github-repo（需设置 `branch`）  |
| `repo-raw-branch`  | `…/raw/branch/{branch}`                  | gitcode-repo（需设置 `branch`） |
| `sf-download`      | SourceForge 下载基址                     | sourceforge-release             |
| `url`              | 最终 URL 去除文件名后                    | fixed-link                      |

### 各来源 metadata 键

| 来源                  | Metadata 键                                                                                                                                                                                         |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `github-release`      | `repo`, `owner`, `repo_name`, `tag_name`, `release_name`, `html_url`, `tarball_url`, `zipball_url`, `published_at`, `asset_name`, `asset_url`                                                       |
| `github-tag`          | `repo`, `owner`, `repo_name`, `tag_name`, `commit_sha`, `zipball_url`, `tarball_url`                                                                                                                |
| `github-repo`         | `repo`, `owner`, `repo_name`, `full_sha`, `branch`, `html_url`, `commit_message`, `commit_date`, `zipball_url`, `tarball_url`                                                                       |
| `gitcode-release`     | `repo`, `owner`, `repo_name`, `tag_name`, `release_name`, `published_at`, `asset_name`, `asset_url`, `release_download_prefix`, `repo_raw_prefix`                                                   |
| `gitcode-tag`         | `repo`, `owner`, `repo_name`, `tag_name`, `commit_sha`, `tag_archive_prefix`, `repo_raw_prefix`                                                                                                     |
| `gitcode-repo`        | `repo`, `owner`, `repo_name`, `full_sha`, `branch`, `html_url`, `commit_message`, `commit_date`, `zipball_url`, `tarball_url`, `commit_archive_prefix`, `repo_raw_prefix`, `repo_raw_branch_prefix` |
| `json`                | `raw_value`（json-path 提取的原始值）                                                                                                                                                               |
| `sourceforge-release` | `filename`, `download_url`, `release_name`, `release_date`                                                                                                                                          |
| `fixed-link`          | `final_url`, `filename`, `content_type`, `last_modified`, `etag`, `content_length`                                                                                                                  |
| `webpage-tag`         | `page_url`, `matched_text`, `matched_html`, 元素属性（`href`, `src`, …）                                                                                                                            |
| `webpage-text`        | `page_url`                                                                                                                                                                                          |
| `webpage-script`      | `page_url`                                                                                                                                                                                          |
| `winget`              | `winget_id`, `raw_version`                                                                                                                                                                          |
| `external-command`    | —                                                                                                                                                                                                   |

`{version}` **始终**对所有来源类型可用。

---

来源的最终配置由 **software 级别** 和 **channel 级别** 合并而成。channel 级别的参数会覆盖 software 级别的同名参数。若使用了自定义来源（`[sources]`），`resolve_sources` 会递归解析并合并。

> **提示：** 当 channel 级别的来源与 software 级别完全相同时，可以省略 `[softwares.channels.sources]` 部分——channel 会自动继承 software 级别的来源。仅当需要为特定 channel 覆盖或新增来源类型时，才需添加 `[softwares.channels.sources]`。
>
> `channels` 数组为可选。没有 channel 的软件（或其所有 channel 均未配置来源）会在 `list` 命令、GUI Dashboard 和 Check Updates 中隐藏，但仍可通过 `show` 查看，并通过 CLI `repo` 子命令或 GUI Manage Repository 编辑。

---

## 仓库级默认参数 `[config]`

为所有软件的内置来源类型设置默认参数。优先级低于软件级别和 channel 级别的参数，高于各来源类型内置的默认值。不支持自定义来源（`[[sources]]`）。

```toml
[config.github-release]
include-prerelease = true
api-key = "github_pat_..."
```

参数优先级（从高到低）：

1. **Channel 级别** — channel 中的来源参数优先级最高
2. **Software 级别** — 软件定义中的来源参数
3. **自定义来源级别** — `[[sources]]` 模板中定义的参数
4. **仓库级别** — `[config]` 默认参数
5. **内置默认值** — 各来源类型硬编码的默认值

---

## 来源类型

所有来源都使用 `(?P<version>...)` 命名捕获组从原始文本中提取版本号。

### `external-command`

执行外部命令，从 stdout 中提取版本。

> **提示：** `tools/scripts/` 目录附带了示例脚本（如 `fetch_json.py`），展示了如何编写自己的外部命令脚本。如果只需要从 JSON API 获取数据，推荐使用内置的 [`json`](#json) 来源——无需外部脚本和 Python 环境。

| 参数            | 必需 | 默认值     | 说明                                            |
| --------------- | ---- | ---------- | ----------------------------------------------- |
| `args`          | 是   | —          | 命令及其参数数组，`arg<n>` 的简写形式，两者互斥 |
| `arg<n>`        | 是   | —          | 命令及其参数，按 `<n>` 数字排序构建（n>=0）     |
| `version-regex` | 是   | —          | 从 stdout 提取版本的正则                        |
| `env`           | 否   | —          | 设置环境变量表                                  |
| `cwd`           | 否   | `scripts/` | 工作目录                                        |
| `timeout`       | 否   | `30`       | 命令执行超时时间（秒）                          |

```toml
# 推荐使用 `args` 数组（大多数场景）
[softwares.sources.external-command]
args = ["python3", "check_version.py", "--flag"]
version-regex = '(?P<version>[0-9.]+)'

[softwares.sources.external-command.env]
PATH = "/usr/local/bin"
```

`args` 数组是推荐的简写形式。`arg0`、`arg1`、... 编号键形式仍然支持向后兼容，
以及在自定义源条件参数中使用：

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "check_version.py"
arg2 = "--flag"
version-regex = '(?P<version>[0-9.]+)'
```

两种形式**互斥**——不能在同一源定义中同时使用 `args` 和 `arg<n>`。

### `fixed-link`

对一个固定 URL 发 HEAD 请求，用以下方式之一确定版本：

- 如果配置了 `version-in-url`：从最终 URL（追踪重定向后）中用正则提取版本
- 如果配置了 `version-in-filename`：从 URL 文件名或 `Content-Disposition` 头中提取版本（同时识别标准 `filename` 和 RFC 5987 `filename*=` 参数，其他参数如 `size` 等会被忽略）
- 否则：使用 `Last-Modified` 或 `Date` 响应头的时间戳（格式 `YYYY-MM-DD HH:MM:SS`）

`version-in-url` 和 `version-in-filename` 互斥，不能同时使用。

| 参数                  | 必需 | 默认值 | 说明                                                     |
| --------------------- | ---- | ------ | -------------------------------------------------------- |
| `url`                 | 是   | —      | 目标文件 URL                                             |
| `version-in-url`      | 否   | —      | 从最终 URL 提取版本的正则；与 `version-in-filename` 互斥 |
| `version-in-filename` | 否   | —      | 从文件名提取版本的正则；与 `version-in-url` 互斥         |
| `headers`             | 否   | —      | 自定义 HTTP 请求头（见下方说明）                         |
| `timeout`             | 否   | `30`   | HTTP 请求超时时间（秒）                                  |

```toml
[softwares.sources.fixed-link]
url = "https://example.com/app-v1.2.3.zip"
version-in-filename = 'v(?P<version>[0-9.]+)'
```

```toml
[softwares.sources.fixed-link]
url = "https://dl.example.com/apps/1.2.3/download"
version-in-url = '/(?P<version>[0-9.]+)/'
```

### `github-release`

从 GitHub 最新 Release 中获取版本信息。

| 参数                 | 必需 | 默认值                   | 说明                                                                                 |
| -------------------- | ---- | ------------------------ | ------------------------------------------------------------------------------------ |
| `repo`               | 是   | —                        | GitHub 仓库名，格式 `owner/repo`                                                     |
| `type`               | 是   | —                        | 要获取的发布数据类型。可选值：`"tag"`（发布标签）或 `"title"`（发布标题）。          |
| `version-regex`      | 是   | —                        | 从 tag/title 中提取版本的正则表达式                                                  |
| `base-url`           | 否   | `https://api.github.com` | GitHub API 基础 URL（用于自托管 GitHub）                                             |
| `api-key`            | 否   | —                        | GitHub API 密钥（提高速率限制）；未设置时回退到 `GH_TOKEN` / `GITHUB_TOKEN` 环境变量 |
| `include-prerelease` | 否   | `false`                  | 为 `true` 时，回退模式也会匹配预发布版；详见下方说明                                 |
| `timeout`            | 否   | `30`                     | HTTP 请求超时时间（秒）                                                              |

```toml
[softwares.sources.github-release]
repo = "ip7z/7zip"
type = "tag"
version-regex = '(?P<version>.+)'
```

> **说明：**
>
> - 如果 `version-regex` 无法匹配最新 release，会自动回退到遍历最近的 releases（最多 10 页），返回最新一个能匹配的版本。
> - 回退时默认跳过预发布版。设置 `include-prerelease = true` 以同时考虑预发布版。

### `github-repo`

获取 GitHub 仓库最新 commit 的 SHA（用于追踪开发版）。

| 参数         | 必需 | 默认值                   | 说明                                                                 |
| ------------ | ---- | ------------------------ | -------------------------------------------------------------------- |
| `repo`       | 是   | —                        | GitHub 仓库名，格式 `owner/repo`                                     |
| `branch`     | 否   | 默认分支                 | 目标分支名                                                           |
| `sha-length` | 否   | `12`                     | 短 SHA 长度（范围 6–40）；例如 `7` 表示 7 位 SHA                     |
| `base-url`   | 否   | `https://api.github.com` | GitHub API 基础 URL                                                  |
| `api-key`    | 否   | —                        | GitHub API 密钥；未设置时回退到 `GH_TOKEN` / `GITHUB_TOKEN` 环境变量 |
| `timeout`    | 否   | `30`                     | HTTP 请求超时时间（秒）                                              |

```toml
[softwares.sources.github-repo]
repo = "astral-sh/uv"
branch = "main"
```

### `github-tag`

从 GitHub 仓库的 git tag 中获取版本信息。适用于项目打了 tag 但未使用 GitHub Releases 的情况。

| 参数            | 必需 | 默认值                   | 说明                                                                                 |
| --------------- | ---- | ------------------------ | ------------------------------------------------------------------------------------ |
| `repo`          | 是   | —                        | GitHub 仓库名，格式 `owner/repo`                                                     |
| `version-regex` | 是   | —                        | 从 tag 名提取版本的正则表达式                                                        |
| `base-url`      | 否   | `https://api.github.com` | GitHub API 基础 URL（用于自托管 GitHub）                                             |
| `api-key`       | 否   | —                        | GitHub API 密钥（提高速率限制）；未设置时回退到 `GH_TOKEN` / `GITHUB_TOKEN` 环境变量 |
| `timeout`       | 否   | `30`                     | HTTP 请求超时时间（秒）                                                              |

```toml
[softwares.sources.github-tag]
repo = "my-org/my-repo"
version-regex = 'v(?P<version>[0-9.]+)'
```

> **说明：** Tags 从 GitHub API 按创建时间排序（最新的在前），最多翻 10 页。返回第一个匹配 `version-regex` 的 tag。

### `gitcode-release`

从 GitCode（gitcode.com）发布版获取版本信息。

| 参数                 | 必需 | 默认值                           | 说明                                                                      |
| -------------------- | ---- | -------------------------------- | ------------------------------------------------------------------------- |
| `repo`               | 是   | —                                | GitCode 仓库名，格式 `owner/repo`                                         |
| `type`               | 是   | —                                | 获取的数据类型。可选：`"tag"`（发布标签）或 `"title"`（发布标题）         |
| `version-regex`      | 是   | —                                | 从 tag/title 提取版本的正则表达式                                         |
| `base-url`           | 否   | `https://api.gitcode.com/api/v5` | GitCode API 基础 URL（用于自托管）                                        |
| `api-key`            | 否   | —                                | GitCode API 密钥（提高速率限制）；未设置时回退到 `GITCODE_TOKEN` 环境变量 |
| `include-prerelease` | 否   | `false`                          | 当为 `true` 时，也会匹配预发布版                                          |
| `timeout`            | 否   | `30`                             | HTTP 请求超时时间（秒）                                                   |

```toml
[softwares.sources.gitcode-release]
repo = "owner/repo"
type = "tag"
version-regex = '(?P<version>.+)'
```

> **说明：**
>
> - GitCode API 的发布版列表按创建时间排序；源会按创建时间倒序请求（`direction=desc`）并翻页（最多 10 页），返回第一个匹配 `version-regex` 的发布版。
> - 默认跳过预发布版。设置 `include-prerelease = true` 也会考虑预发布版。
> - GitCode API 返回的 `browser_download_url` 域名是 `api.gitcode.com`，源内部会自动改写为 `gitcode.com`，以确保 glob 匹配和 `{asset_url}` 模板生成的下载链接可用。

### `gitcode-repo`

获取 GitCode 仓库的最新提交 SHA（用于跟踪开发版本）。

| 参数         | 必需 | 默认值                           | 说明                                                      |
| ------------ | ---- | -------------------------------- | --------------------------------------------------------- |
| `repo`       | 是   | —                                | GitCode 仓库名，格式 `owner/repo`                         |
| `branch`     | 否   | 默认分支                         | 目标分支名                                                |
| `sha-length` | 否   | `12`                             | 短 SHA 长度（范围 6–40）；如 `7` 表示 7 字符 SHA          |
| `base-url`   | 否   | `https://api.gitcode.com/api/v5` | GitCode API 基础 URL                                      |
| `api-key`    | 否   | —                                | GitCode API 密钥；未设置时回退到 `GITCODE_TOKEN` 环境变量 |
| `timeout`    | 否   | `30`                             | HTTP 请求超时时间（秒）                                   |

```toml
[softwares.sources.gitcode-repo]
repo = "owner/repo"
branch = "main"
```

### `gitcode-tag`

从 GitCode 仓库获取 git 标签，并从标签名提取版本。适用于项目只打 tag 但不使用 GitCode Releases 的情况。

| 参数            | 必需 | 默认值                           | 说明                                                                      |
| --------------- | ---- | -------------------------------- | ------------------------------------------------------------------------- |
| `repo`          | 是   | —                                | GitCode 仓库名，格式 `owner/repo`                                         |
| `version-regex` | 是   | —                                | 从 tag 名提取版本的正则表达式                                             |
| `base-url`      | 否   | `https://api.gitcode.com/api/v5` | GitCode API 基础 URL（用于自托管）                                        |
| `api-key`       | 否   | —                                | GitCode API 密钥（提高速率限制）；未设置时回退到 `GITCODE_TOKEN` 环境变量 |
| `timeout`       | 否   | `30`                             | HTTP 请求超时时间（秒）                                                   |

```toml
[softwares.sources.gitcode-tag]
repo = "my-org/my-repo"
version-regex = 'v(?P<version>[0-9.]+)'
```

> **说明：** Tags 从 GitCode API 按创建时间排序（最新的在前），最多翻 10 页。返回第一个匹配 `version-regex` 的 tag。GitCode API 返回的部分 URL 使用 `api.gitcode.com` 域名，源内部会自动改写为 `gitcode.com`。

### `json`

从 URL 获取 JSON，并使用点分隔路径提取值。这是示例脚本 [`fetch_json.py`](../tools/scripts/README_cn.md) 的内置等价实现。

| 参数            | 必需 | 默认值 | 说明                                                           |
| --------------- | ---- | ------ | -------------------------------------------------------------- |
| `url`           | 是   | —      | 返回 JSON 的目标 URL                                           |
| `json-path`     | 是   | —      | 点分隔路径，指向目标值（如 `tag_name`、`releases.0.tag_name`） |
| `version-regex` | 是   | —      | 从提取值中匹配版本的正则表达式                                 |
| `method`        | 否   | `GET`  | HTTP 方法。可选值：`"GET"`、`"POST"`。                         |
| `data`          | 否   | —      | 请求体（未显式设置 `method` 时隐含 POST）                      |
| `headers`       | 否   | —      | 自定义 HTTP 请求头（见[通用参数](#自定义请求头-headers)）      |
| `timeout`       | 否   | `30`   | HTTP 请求超时时间（秒）                                        |

```toml
[softwares.sources.json]
url = "https://api.github.com/repos/owner/repo/releases/latest"
json-path = "tag_name"
version-regex = 'v(?P<version>[0-9.]+)'
```

需要认证或 POST 的 API 端点：

```toml
[softwares.sources.json]
url = "https://api.example.com/endpoint"
json-path = "result.version"
method = "POST"
data = '{"query":"status"}'
version-regex = '(?P<version>.+)'

[softwares.sources.json.headers]
Authorization = "Bearer YOUR_TOKEN"
```

### `sourceforge-release`

通过 SourceForge 的 `best_release.json` API 获取项目最新发布版本，
从文件名中提取版本号。

| 参数            | 必需 | 默认值 | 说明                                        |
| --------------- | ---- | ------ | ------------------------------------------- |
| `project`       | 是   | —      | SourceForge 项目名                          |
| `version-regex` | 是   | —      | 从发布文件名提取版本的正则表达式            |
| `platform`      | 否   | 自动   | 平台过滤：`"windows"`、`"mac"` 或 `"linux"` |
| `timeout`       | 否   | `30`   | HTTP 请求超时时间（秒）                     |

API 返回的 `filename` 字段（如 `/WinSCP/6.5.6/WinSCP-6.5.6-Setup.exe`）
会与 `version-regex` 匹配。如果指定了 `platform`，则使用对应平台的条目；
否则使用默认发布文件。

程序默认发送 Windows 浏览器 User-Agent，SourceForge 会将 Windows 版本
作为默认发布。可通过 `platform` 指定其他平台（`"mac"` 或 `"linux"`）
来获取对应平台的发布文件。

```toml
[softwares.sources.sourceforge-release]
project = "winscp"
version-regex = '(?P<version>[0-9.]+)'
```

### `webpage-script`

抓取网页，发现外部 `<script src="...">` 标签，获取其内容，并从合并后的 JS 内容中提取版本号。适用于那些使用动态 JS 技术显示版本信息的网站——版本数据在 JS 文件中，每次更新时 JS 文件路径会变化（如 `app.abc123.js` → `app.def456.js`），但 HTML 始终引用最新的文件。

| 参数               | 必需 | 默认值 | 说明                                                      |
| ------------------ | ---- | ------ | --------------------------------------------------------- |
| `url`              | 是   | —      | 目标网页 URL                                              |
| `version-regex`    | 是   | —      | 从合并的 JS 内容中提取版本的正则表达式                    |
| `script-src-regex` | 否   | —      | 过滤 script 标签 src 属性的正则，仅抓取匹配的脚本         |
| `headers`          | 否   | —      | 自定义 HTTP 请求头（见[通用参数](#自定义请求头-headers)） |
| `timeout`          | 否   | `30`   | HTTP 请求超时时间（秒）                                   |

该来源分三步工作：

1. **获取 HTML** — 下载 `url` 指定的页面
2. **发现脚本** — 找到所有 `<script src="...">` 元素；若设置了 `script-src-regex`，仅保留 `src` 属性匹配的脚本
3. **提取版本** — 并发抓取所有匹配的脚本，合并内容，应用 `version-regex` 提取版本

```toml
[softwares.sources.webpage-script]
url = "https://example.com/download"
script-src-regex = "version"
version-regex = 'version\s*=\s*"(?P<version>[0-9.]+)"'
```

配合自定义请求头：

```toml
[softwares.sources.webpage-script]
url = "https://example.com/download"
version-regex = '(?P<version>[0-9.]+)'

[softwares.sources.webpage-script.headers]
Referer = "https://example.com"
```

### `webpage-tag`

抓取网页中 CSS 选择器匹配元素的文本内容，再用正则提取版本。

| 参数            | 必需 | 默认值  | 说明                                                             |
| --------------- | ---- | ------- | ---------------------------------------------------------------- |
| `url`           | 是   | —       | 目标网页 URL                                                     |
| `selector`      | 是   | —       | CSS 选择器                                                       |
| `version-regex` | 是   | —       | 从元素纯文本中提取版本的正则                                     |
| `headers`       | 否   | —       | 自定义 HTTP 请求头（见下方说明）                                 |
| `entire-tag`    | 否   | `false` | 若为 `true`，正则将搜索整个元素 HTML（含属性），而不仅是内部文本 |
| `timeout`       | 否   | `30`    | HTTP 请求超时时间（秒）                                          |

```toml
[softwares.sources.webpage-tag]
url = "https://example.com/download"
selector = ".version-tag"
version-regex = 'v(?P<version>[0-9.]+)'

[softwares.sources.webpage-tag.headers]
Referer = "https://example.com"
```

### `webpage-text`

抓取整个网页的文本内容，用正则全局搜索版本。

| 参数            | 必需 | 默认值 | 说明                             |
| --------------- | ---- | ------ | -------------------------------- |
| `url`           | 是   | —      | 目标网页 URL                     |
| `version-regex` | 是   | —      | 从页面全文匹配版本的正则         |
| `headers`       | 否   | —      | 自定义 HTTP 请求头（见下方说明） |
| `timeout`       | 否   | `30`   | HTTP 请求超时时间（秒）          |

```toml
[softwares.sources.webpage-text]
url = "https://example.com/version.txt"
version-regex = '(?P<version>.+)'
```

### `winget`

从 Windows 包管理器（WinGet）Source V2 缓存中查询版本。

| 参数            | 必需 | 默认值                                   | 说明                                                                                                        |
| --------------- | ---- | ---------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `winget-id`     | 是   | —                                        | WinGet 包 ID                                                                                                |
| `version-regex` | 否   | —                                        | 可选正则表达式，从原始 WinGet 版本串中提取干净版本（例如去除 `v` 前缀）。未设置时直接使用缓存中的原始版本。 |
| `source-url`    | 否   | `https://cdn.winget.microsoft.com/cache` | 自定义 WinGet 缓存源 URL                                                                                    |
| `timeout`       | 否   | `30`                                     | HTTP 请求超时时间（秒）                                                                                     |

```toml
[softwares.sources.winget]
winget-id = "7zip.7zip"
```

配合 version-regex 和 version-type：

```toml
[softwares.sources.winget]
winget-id = "Some.Package"
version-regex = 'v(?P<version>[0-9.]+)'
version-type = "dotted"
```

WinGet 缓存在 `check` 命令的预扫描阶段自动刷新（每个唯一 `source-url` 只刷新一次）。

---

## 通用参数

### 自定义请求头 `headers`

`fixed-link`、`json`、`webpage-script`、`webpage-tag`、`webpage-text` 支持通过 `headers` 参数设置自定义 HTTP 请求头。在 TOML 中以子表形式指定：

```toml
[softwares.sources.webpage-tag.headers]
User-Agent = "MyCustomAgent/1.0"
Referer = "https://example.com"
Cookie = "session=abc123"
```

### 版本类型 `version-type`

指定来源的版本类型，用于 `list` 命令中对同一 channel 内同类型的来源进行合并显示。默认值取决于来源类型（见下表）。

> **注意：** `version-type` 仅对使用 `version-regex`、`version-in-filename` 或 `version-in-url` 的来源有意义。对于 `winget`，来源版本是内置的，因此该字段可选（无需 `version-regex`）。

| 值           | 说明                                                                                     |
| ------------ | ---------------------------------------------------------------------------------------- |
| `"text"`     | 纯文本，不做比较和合并，每个来源独立显示一行                                             |
| `"dotted"`   | 点分数字版本（如 `1.2.3`、`0.1.3.4-beta1+git2`），按语义比较合并。**多数来源的默认值。** |
| `"date"`     | 仅日期（如 `2024-01-15` 或 `2024.01.15`），按时间比较合并                                |
| `"datetime"` | 日期时间（如 `2024-01-15 10:30:00`），按时间比较合并                                     |

**各来源类型的默认值：**

| 来源类型                          | 默认 `version-type` | 说明                                                                                           |
| --------------------------------- | ------------------- | ---------------------------------------------------------------------------------------------- |
| `fixed-link`（无 `version-in-*`） | `datetime`          | 回退到 `Last-Modified`/`Date` 头。`version-type` 被忽略（类型始终为 `datetime`）。             |
| `fixed-link`（有 `version-in-*`） | `dotted`            | 用户可覆盖为任意类型。                                                                         |
| `github-repo`                     | `text`              | 取 commit SHA — 固定为 `text`。不支持 `version-type`。使用 `sha-length` 而非 `version-regex`。 |
| `webpage-script`                  | `dotted`            | `version-regex` 为必填。`script-src-regex` 可选过滤脚本。                                      |
| `winget`                          | `dotted`            | `version-regex` 可选。`version-type` 可独立设置。                                              |
| 其他（github-release、json 等）   | `dotted`            | `version-regex` 是该类来源的必填字段。`version-type` 可选（默认 `dotted`）。                   |

同一 channel 内多个来源若设置了相同的非 `"text"` 类型，`list` 命令会合并显示为最新版本。合并规则：

- **`"dotted"`**：数字段逐位比较，短数组末尾补零。段数更多的版本优先（如 `5.3.0` > `5.3`）；段数相同时无前导零的更优（如 `3.10.303.10` > `3.010.0303.0010`）
- **`"date"`** / **`"datetime"`**：按日期先后取最新
- **`"text"`**：不合并，保留原始逐个来源显示

```toml
[softwares.sources.github-release]
repo = "ip7z/7zip"
version-regex = '(?P<version>.+)'
version-type = "dotted"
```

`version-type` 遵循现有参数继承规则（channel 覆盖 software），也可在自定义来源模板中设置。

---

## 自定义来源 `[[sources]]`

自定义来源允许以已有来源类型为 `base`，预定义参数模板，并在软件配置中按名称引用。

```toml
[[sources]]
name = "my-app-github"        # 自定义来源名称
base = "github-release"       # 基类型：仅限内置来源类型
description = "我的自定义 GitHub Release 来源"  # 用户可编辑的描述（可选）

# 声明需要的参数（由引用的软件在 params 中提供）
[[sources.args]]
name = "project"                 # 参数名
required = true               # 是否必需
description = "目标项目名"        # 参数描述（可选）

[[sources.args]]
name = "token"
required = false
description = "GitHub API 令牌"

# 基础参数（可使用 {arg_name} 引用传入的参数值）
[sources.params]
repo = "my-org/{project}"
type = "tag"
version-regex = '(?P<version>.+)'

# 条件参数：仅当某个参数存在/不存在时额外注入
[[sources.params.if]]
condition = "arg-exists"       # 条件："arg-exists" 或 "arg-not-exist"
arg = "token"                  # 检查的参数名

[sources.params.if.params]
api-key = "{token}"
```

### 条件参数

| 条件            | 说明                             |
| --------------- | -------------------------------- |
| `arg-exists`    | 当指定参数存在时，注入额外参数   |
| `arg-not-exist` | 当指定参数不存在时，注入额外参数 |

### 参数模板

自定义来源的 `params` 中可以使用 `{arg_name}` 语法引用调用方传入的值（通过 `strfmt` 库实现模板替换）。

### 基类型限制

`base` 必须是内置来源类型，自定义来源不能继承其他自定义来源。

### 使用自定义来源

在软件配置中直接以自定义来源的 `name` 作为来源表键：

```toml
[softwares.sources.my-app-github]
project = "my-app"
```

### 来源实例描述

软件或频道下的每个来源实例可以有自己的 `description` 字段，作为来源参数表内的一个键存储。在 CLI `show` 命令和 GUI Dashboard 中显示。

该字段描述的是它所写的那份定义，**不会跨层级继承**：频道级来源若未写 `description`，即使软件级同类型来源有描述也不会显示。真正的配置参数则按 [配置合并规则](#配置合并规则) 合并。

```toml
[softwares.channels.sources.github-release]
description = "Tags page"
repo = "ip7z/7zip"
type = "tag"
version-regex = '(?P<version>.+)'
```

## 配置合并规则

1. `resolve_sources()` 按顺序合并 **repo 级别**、**software 级别** 和 **channel 级别** 的来源配置
2. channel 参数覆盖 software 参数，software 参数覆盖 repo 参数
3. 若 channel 未定义任何来源，则仅使用 software 级别和 repo 级别的来源（无需覆盖）
4. 自定义来源（`Custom`）通过 `[[sources]]` 定义的模板递归解析为具体类型
5. 最终的 `SourceConfig` 只包含具体来源类型（`GitHubRelease`、`WinGet` 等，不含 `Custom`）

## 版本正则规则

所有 `version-regex`、`version-in-filename` 和 `version-in-url` 必须包含 `(?P<version>...)` 命名捕获组。
程序只提取该命名组匹配的内容作为版本号。

示例：

```regex
# 匹配 "1.2.3"
(?P<version>[0-9.]+)

# 匹配 "v1.2.3" 中的 "1.2.3"
v(?P<version>[0-9.]+)

# 从 "App Version 1.2.3.456" 中提取
App Version (?P<version>[0-9.]+)
```

> **重要：** `version` 捕获组应只匹配纯粹的版本号。任何 `v`/`V` 前缀或其他装饰必须放在命名组*之外*（如第二个示例所示）。程序的版本比较逻辑期望干净的版本字符串，不会自动去除前缀。```
