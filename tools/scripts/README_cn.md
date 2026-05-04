# 辅助脚本

本目录下的脚本专用于 `repo.toml` 中的 `external-command` 数据源。将脚本复制（或符号链接）
到你的数据目录的 `scripts/` 文件夹下——这是外部命令的默认工作目录。

## 可用脚本

### fetch_json.py

从 URL 获取 JSON，并使用点分隔路径提取值。

```bash
python3 fetch_json.py <url> <json-path>
```

路径语法支持字典键和数字数组索引：

| 表达式 | 说明 |
|--------|------|
| `tag_name` | 顶级键 |
| `data.version` | 嵌套键 |
| `releases.0.tag_name` | 数组索引后取键 |

#### repo.toml 集成

```toml
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

脚本将提取的值输出到 stdout，`version-regex` 从中提取版本字符串。
如果路径不存在或请求失败，脚本以非零退出码退出并在 stderr 输出错误信息，
`external-command` 会将其视为检查失败。

退出码：`0` 成功，`1` 网络错误，`2` JSON 解析错误，`3` 路径不存在。

无第三方依赖——仅使用 Python 3 标准库。
