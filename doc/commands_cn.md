# 命令参考

## 全局参数

以下参数必须放在子命令**之前**：

| 参数                | 说明                                                |
| ------------------- | --------------------------------------------------- |
| `--color <MODE>`    | 颜色模式：`auto`、`always`、`never`（默认：`auto`） |
| `--data-dir <PATH>` | 指定实例数据目录                                    |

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
instckr check --exclude-ids "vim.vim:nightly,firefox:beta"   # 排除特定频道
instckr check --include-ids "firefox:stable:beta,chrome"     # 混合频道和软件级别
instckr check --retry 3
```

| 参数                  | 说明                                                                                                                                                                                                       |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `-q`, `--quiet`       | 隐藏每个源的检查输出                                                                                                                                                                                       |
| `--include-ids <IDS>` | 逗号分隔的要检查的条目。使用 `id:channel` 选择特定频道，频道可用 `:` 进一步拆分（如 `vim.vim:stable:beta` 选择两个频道）；纯 id 选择该软件的所有频道（精确匹配，不区分大小写）                             |
| `--exclude-ids <IDS>` | 逗号分隔的要跳过的条目。使用 `id:channel` 排除特定频道，频道可用 `:` 进一步拆分（如 `vim.vim:stable:beta` 排除两个频道）；纯 id 跳过该软件的所有频道。优先级高于 `--include-ids`（精确匹配，不区分大小写） |
| `--retry <N>`         | 失败时最多重试 N 次（默认: 3）                                                                                                                                                                             |

> 详细令牌格式规范请参见 [ID 过滤器语法](#id-过滤器语法)。

## `list` — 列出已配置的软件

列出所有已配置的软件，通过比较 `current.db` 和 `local.db` 显示更新状态。

```bash
instckr list
instckr list --format json
instckr list --include-id "7zip.7zip"
instckr list --include-name "7-Zip"
```

| 参数                    | 说明                                     |
| ----------------------- | ---------------------------------------- |
| `--format <FORMAT>`     | 输出格式：`table`（默认）或 `json`       |
| `--include-id <ID>`     | 按软件 id 过滤（子串匹配，不区分大小写） |
| `--include-name <NAME>` | 按软件名称过滤（子串匹配，不区分大小写） |
| `-o`, `--only-outdated` | 只显示有可用更新的软件                   |
| `--with-check-time`     | 在输出中包含上次检查时间                 |

> `--include-id` 和 `--include-name` 互斥。两者均为子串匹配，例如 `--include-id "7zip"` 可匹配 `7zip.7zip`。

## `show` — 查看软件详情

按 id 显示单个软件的每个数据源的详细信息，包括版本号、检查时间和下载地址（含描述）。

```bash
instckr show 7zip.7zip
instckr show 7zip.7zip --format json
```

| 参数                | 说明                              |
| ------------------- | --------------------------------- |
| `--format <FORMAT>` | 输出格式：`text`（默认）或 `json` |

## `refresh` — 确认当前版本

将 `current.db` 的条目复制到 `local.db`，确认当前版本为已采纳的新基线。

```bash
instckr refresh
instckr refresh -q
instckr refresh --include-ids "7zip.7zip,vlc.vlc"
instckr refresh --exclude-ids "7zip.7zip"
```

| 参数                  | 说明                                                     |
| --------------------- | -------------------------------------------------------- |
| `-q`, `--quiet`       | 隐藏每个源的检查输出                                     |
| `--include-ids <IDS>` | 逗号分隔的要刷新的条目。使用 `id:channel` 选择特定频道。 |
| `--exclude-ids <IDS>` | 逗号分隔的要跳过的条目。使用 `id:channel` 跳过特定频道。 |

> 详细令牌格式规范请参见 [ID 过滤器语法](#id-过滤器语法)。

## `repo` — 管理配置文件

提供 CLI 接口来修改 `repo.toml`，无需手动编辑文件。修改使用 `toml_edit` 库，保留未触及条目的注释和格式。

### `repo source-config` — 仓库级默认配置

管理 `[config]` 部分，定义应用到所有同类型源的默认参数。每个源类型成为 `[config]` 下的子表键：

```toml
[config.json]
method = "POST"
```

```bash
# 添加某个源类型的默认配置
instckr repo source-config add json

# 删除
instckr repo source-config remove json

# 设置参数（值类型：自动）
instckr repo source-config set json method=POST --value-type string

# 取消设置参数
instckr repo source-config unset json method
```

| 参数                  | 说明                                                                   |
| --------------------- | ---------------------------------------------------------------------- |
| `source_type`         | 源类型键（如 `json`、`github-release`）                                |
| `kv`                  | 要设置的 key=value 参数                                                |
| `--value-type <TYPE>` | 值解释模式：`auto`、`string`、`bool`、`json`、`number`（默认：`auto`） |

> **值类型说明：**
>
> - `auto` — 自动推断（`true`/`false` → 布尔，数字 → 数字，其他 → 字符串）
> - `string` — 始终作为字符串
> - `bool` — 解析为布尔值（`true`/`false`）
> - `json` — 解析为 JSON 值
> - `number` — 解析为整数或浮点数

### `repo software` — 软件条目

管理 `[[softwares]]` 部分：添加、修改或删除软件条目。

```bash
# 添加新软件（自动创建 stable 频道）
instckr repo software add some.id "Some App"
instckr repo software add some.id "Some App" --description "文件压缩工具"

# 修改 id、显示名称和/或描述
instckr repo software modify some.id --new-id other.id --new-name "Other App"
instckr repo software modify some.id --description "更新后的描述"
instckr repo software modify some.id --description ""  # 清除描述

# 删除软件
instckr repo software remove other.id
instckr repo software remove other.id -y    # 跳过确认
```

#### `repo software source-config` — 软件源配置

管理特定软件的 `[softwares.sources]` 子表。每个源类型是表中的一个键：

```toml
[softwares.sources.json]
url = "https://example.com/api.json"
```

```bash
# 为软件添加源
instckr repo software source-config add some.id json

# 设置该源的参数（值类型：自动）
instckr repo software source-config set some.id json url=https://example.com/api.json

# 取消设置参数
instckr repo software source-config unset some.id json url

# 删除整个源
instckr repo software source-config remove some.id json
```

| 参数                  | 说明                                                                   |
| --------------------- | ---------------------------------------------------------------------- |
| `id`                  | 软件 id                                                                |
| `source_type`         | 源类型键（如 `json`、`github-release`）                                |
| `kv`                  | 要设置的 key=value 参数                                                |
| `--value-type <TYPE>` | 值解释模式：`auto`、`string`、`bool`、`json`、`number`（默认：`auto`） |

> **值类型说明：**
>
> - `auto` — 自动推断（`true`/`false` → 布尔，数字 → 数字，其他 → 字符串）
> - `string` — 始终作为字符串
> - `bool` — 解析为布尔值（`true`/`false`）
> - `json` — 解析为 JSON 值
> - `number` — 解析为整数或浮点数

#### `repo software channel` — 软件频道

管理 `[[softwares.channels]]` 数组。

```bash
# 添加频道
instckr repo software channel add some.id beta
instckr repo software channel add some.id beta --description "Beta 测试版"

# 重命名频道和/或更新描述
instckr repo software channel modify some.id beta --new-name preview
instckr repo software channel modify some.id beta --description "更新后的描述"
instckr repo software channel modify some.id beta --description ""  # 清除描述

# 删除频道
instckr repo software channel remove some.id preview
instckr repo software channel remove some.id preview -y
```

##### `repo software channel source` — 频道源配置

管理频道内的 `[softwares.channels.sources]` 子表。操作与 software source-config 相同，但作用域限定到特定频道。

```bash
instckr repo software channel source add some.id stable json
instckr repo software channel source set some.id stable json url=https://example.com/api.json
instckr repo software channel source unset some.id stable json url
instckr repo software channel source remove some.id stable json
```

| 参数                  | 说明                                                                   |
| --------------------- | ---------------------------------------------------------------------- |
| `id`                  | 软件 id                                                                |
| `channel`             | 频道名称                                                               |
| `source_type`         | 源类型键（如 `json`、`github-release`）                                |
| `kv`                  | 要设置的 key=value 参数                                                |
| `--value-type <TYPE>` | 值解释模式：`auto`、`string`、`bool`、`json`、`number`（默认：`auto`） |

> **值类型说明：**
>
> - `auto` — 自动推断（`true`/`false` → 布尔，数字 → 数字，其他 → 字符串）
> - `string` — 始终作为字符串
> - `bool` — 解析为布尔值（`true`/`false`）
> - `json` — 解析为 JSON 值
> - `number` — 解析为整数或浮点数

### `repo custom-source` — 自定义源模板

管理 `[[sources]]` 部分，定义可复用的源模板。

```bash
# 定义基于 github-release 的新自定义源
instckr repo custom-source add my-rel --base github-release
instckr repo custom-source add my-rel --base github-release --description "我的自定义源"

# 修改名称、基础类型和/或描述
instckr repo custom-source modify my-rel --new-name my-rel2 --new-base json
instckr repo custom-source modify my-rel --description "更新后的描述"
instckr repo custom-source modify my-rel --description ""  # 清除描述

# 删除自定义源
instckr repo custom-source remove my-rel
instckr repo custom-source remove my-rel -y
```

#### `repo custom-source args` — 参数定义

管理 `[[sources.args]]` 数组，声明模板的必需和可选参数。

```bash
# 添加必需参数
instckr repo custom-source args add my-rel repo --required
instckr repo custom-source args add my-rel repo --required --description "仓库名"

# 添加可选参数
instckr repo custom-source args add my-rel token --required false

# 修改已有参数的必需标志或描述
instckr repo custom-source args modify my-rel token --description "API 令牌"
instckr repo custom-source args modify my-rel token --required true

# 删除参数定义
instckr repo custom-source args remove my-rel repo
```

#### `repo custom-source params` — 参数模板

管理 `[sources.params]` 表和条件参数（`[[sources.params.if]]`）。

```bash
# 设置模板参数（使用 {arg_name} 替换）
instckr repo custom-source params set my-rel repo={repo} token={api-key} --value-type string

# 或仅当参数不存在时注入
instckr repo custom-source params set my-rel use-default=true \
  --condition token not-exist

# 删除普通参数
```

| 参数                     | 说明                                                                   |
| ------------------------ | ---------------------------------------------------------------------- |
| `name`                   | 自定义源名称                                                           |
| `kv`                     | 要设置的 key=value 参数                                                |
| `--condition <ARG> <OP>` | 条件注入：`exists` 或 `not-exist`                                      |
| `--value-type <TYPE>`    | 值解释模式：`auto`、`string`、`bool`、`json`、`number`（默认：`auto`） |

> **值类型说明：**
>
> - `auto` — 自动推断（`true`/`false` → 布尔，数字 → 数字，其他 → 字符串）
> - `string` — 始终作为字符串
> - `bool` — 解析为布尔值（`true`/`false`）
> - `json` — 解析为 JSON 值
> - `number` — 解析为整数或浮点数

### 工作原理

1. 所有 `repo` 命令解析 `repo.toml`，修改内存中的文档后写回文件
2. 未被操作触及的条目保留原有注释和格式（通过 `toml_edit`）
3. 破坏性操作中 `-y` / `--yes` 标志可跳过确认提示
4. 源类型存储为子表键（`[config.json]`、`[softwares.sources.json]`），而非数组条目——这从结构上杜绝了同一层级的重复源类型

## `validate` — 验证配置

验证 `repo.toml` 的正确性，无需连接任何数据源或数据库。报告以下问题：

- 重复的软件 ID
- 引用了未定义的自定义源
- 缺少必填参数、类型不匹配、未知参数（含"did you mean?" 纠错建议）
- 无源参数的空表（可能是拼写错误）

```bash
instckr validate
instckr validate --format json
instckr --data-dir /path/to/instance validate
```

| 选项                | 说明                              |
| ------------------- | --------------------------------- |
| `--format <FORMAT>` | 输出格式：`text`（默认）或 `json` |

> **说明：** 验证遵循参数继承模型（config → software → channel 合并）。仅当软件没有频道时才会检查 software 级的必填参数（频道会补全参数）。自定义源的模板参数不检查必填项（它们在 resolve 时由调用者填充）。

## ID 过滤器语法

`--include-ids` 和 `--exclude-ids` 参数（被 `check`、`refresh` 使用）
接受逗号分隔的令牌列表。每个令牌的格式如下：

| 令牌格式         | 含义                                       |
| ---------------- | ------------------------------------------ |
| `id`             | 选择 `id` 匹配的软件的所有频道（精确匹配） |
| `id:channel`     | 选择特定频道                               |
| `id:ch1:ch2`     | 选择同一软件的多个频道                     |
| `id:ch1:ch2:ch3` | 第一个 `:` 后可列出任意数量的频道          |

**令牌验证规则：**

- 连续逗号产生的空条目（如 `vim.vim,,other`）会被静默忽略。
- 单独的 `:`（无 id、无频道）会发出警告并跳过。
- 以 `:` 开头的令牌（如 `:stable`）会发出警告并跳过。
- 带有空频道名的令牌（尾部 `:` 如 `vim.vim:stable:beta:`，或双 `::` 如 `vim.vim::stable`）会发出警告并跳过。

比较方式为**不区分大小写**的**精确匹配**（不支持子串或通配符）。

## 工作原理

1. `check` 查询所有配置的数据源，将结果写入 `current.db`
2. `refresh` 将 `current.db` 的条目复制到 `local.db`（确认当前版本为已采纳的新基线）
3. `list` 比较 `current.db` 与 `local.db`，显示哪些软件有可用的更新
4. `show` 显示单个软件每个数据源的详细信息

每个软件可定义多个 **channel**（如 `stable`、`beta`），数据源配置在 software 级别和 channel 级别合并，灵活覆盖。
