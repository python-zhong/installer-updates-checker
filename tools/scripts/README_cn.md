# 辅助脚本

本目录下的脚本专用于 `repo.toml` 中的 `external-command` 数据源。将脚本复制（或符号链接）
到你的数据目录的 `scripts/` 文件夹下——这是外部命令的默认工作目录。

> **示例：** `fetch_json.py` 是一个示例脚本，展示了如何编写你自己的 `external-command` 来源。
> 如果需要相同的功能，推荐使用内置的 [`json`](../../doc/config-file_cn.md#json) 来源类型。

## 可用脚本

### fetch_json.py

从 URL 获取 JSON，并使用点分隔路径提取值。

```bash
python3 fetch_json.py [options] <url> <json-path>
```

选项：

| 标志                  | 说明                                            |
| --------------------- | ----------------------------------------------- |
| `--method <method>`   | HTTP 方法（默认 GET，有 `--data` 时自动 POST）  |
| `--data <data>`       | 请求体（隐含 POST，不能与 `--method GET` 共用） |
| `-H, --headers <hdr>` | 自定义请求头，格式 `"Name: Value"`（可重复）    |
| `--no-browser-ua`     | 不发送默认的 User-Agent 头                      |

默认请求头：`Accept: application/json`、`User-Agent: Chrome 120 on Windows`。

路径语法支持字典键和数字数组索引：

| 表达式                | 说明           |
| --------------------- | -------------- |
| `tag_name`            | 顶级键         |
| `data.version`        | 嵌套键         |
| `releases.0.tag_name` | 数组索引后取键 |

#### repo.toml 集成

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

对于需要认证或 POST 的 API：

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "--method"
arg3 = "POST"
arg4 = "-H"
arg5 = "Authorization: Bearer YOUR_TOKEN"
arg6 = "--data"
arg7 = '{"query":"status"}'
arg8 = "https://api.example.com/endpoint"
arg9 = "result.version"
version-regex = '(?P<version>.+)'
```

脚本将提取的值输出到 stdout，`version-regex` 从中提取版本字符串。
如果路径不存在或请求失败，脚本以非零退出码退出并在 stderr 输出错误信息，
`external-command` 会将其视为检查失败。

退出码：`0` 成功，`1` 参数错误，`2` JSON 解析错误，`3` 路径不存在，`4` 网络或 HTTP 错误。

无第三方依赖——仅使用 Python 3 标准库。

#### 配置对比：`external-command` vs 内置 `json`

上面的示例使用的是 `external-command` 方式。使用内置的 `json` 来源可以达到同样的效果，且无需 Python 环境：

<table>
<tr><th>external-command (fetch_json.py)</th><th>内置 json</th></tr>
<tr>
<td>

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

</td>
<td>

```toml
[softwares.sources.json]
url = "https://api.github.com/repos/owner/repo/releases/latest"
json-path = "tag_name"
version-regex = 'v(?P<version>[0-9.]+)'
```

</td>
</tr>
<tr>
<td>

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "--method"
arg3 = "POST"
arg4 = "-H"
arg5 = "Authorization: Bearer TOKEN"
arg6 = "--data"
arg7 = '{"query":"status"}'
arg8 = "https://api.example.com/endpoint"
arg9 = "result.version"
version-regex = '(?P<version>.+)'
```

</td>
<td>

```toml
[softwares.sources.json]
url = "https://api.example.com/endpoint"
json-path = "result.version"
method = "POST"
data = '{"query":"status"}'
version-regex = '(?P<version>.+)'

[softwares.sources.json.headers]
Authorization = "Bearer TOKEN"
```

</td>
</tr>
</table>
