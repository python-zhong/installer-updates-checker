# 常见问题

## 为什么访问某些网站（如 MySQL 下载页）返回 403？

一些网站使用 CDN 反爬服务（如 Akamai），它们会检查 `User-Agent` 头部和 TLS 指纹
来判断是否拦截请求。

默认情况下，`webpage-*` 和 `fixed-link` 源会发送浏览器风格的 User-Agent：

```
Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36
```

如果该 UA 被拦截，可以通过 `headers` 参数覆盖 User-Agent：

```toml
[softwares.sources.webpage-tag.headers]
User-Agent = "curl/8.19.0"
```

这样设置是跨平台有效的，因为只改变了头部值，TLS 栈仍然是平台原生实现的
（Windows 用 schannel、macOS 用 SecureTransport、Linux 用 OpenSSL），
与各平台上 `curl` 使用的 TLS 栈一致，不会被指纹检测标记为不匹配。

## instckr 使用什么 TLS 库？

`reqwest` 使用默认的 `native-tls` 后端：

- **Windows**: schannel
- **macOS**: SecureTransport
- **Linux**: OpenSSL

这通常比 `rustls` 更好，因为：

- 复用系统证书存储（无需管理 CA 包）
- 不同平台有不同的 TLS 指纹，反爬系统更难标记
- rustls 在所有平台上指纹完全一致，容易被识别

## CSS 选择器不匹配，如何调试？

现在错误信息会指出复合选择器（按 `>` 分隔）的哪一部分失败了。例如：

```
selector 'div > .version > span' did not match:
  part 1  'div'  — matched (3)
  part 2  '.version'  — no match
```

这能精确告诉你链条在哪里断开的。也可以使用 GUI 中的
**选择器提取**直观地探索页面 HTML 结构并生成有效的选择器。

## 如何提前验证选择器是否有效？

在 `repo.toml` 中临时添加一个软件条目，运行 `instckr check --include-ids <id>`
来验证。错误信息会指出复合选择器的哪个部分匹配失败（如有），帮助逐步调试。

## 可以添加自定义 HTTP 头部吗？

可以。所有 HTTP 源类型（`webpage-tag`、`webpage-text`、`fixed-link`、`json`）
都支持 `headers` 配置：

```toml
[softwares.sources.webpage-tag.headers]
Referer = "https://example.com"
Cookie = "session=abc123"
```

自定义头部会覆盖默认值（如果指定了 `Accept` 或 `User-Agent` 的话）。

## 如何编写正确的 `version-regex`？

正则中必须包含名为 `version` 的捕获组 `(?P<version>...)`。示例：

| 源文本               | 正则                           | 匹配结果 |
| -------------------- | ------------------------------ | -------- |
| `v1.2.3`             | `v(?P<version>.+)`             | `1.2.3`  |
| `Version 4.5.6`      | `Version (?P<version>[0-9.]+)` | `4.5.6`  |
| `file-1.2.3-x64.exe` | `file-(?P<version>[0-9.]+)`    | `1.2.3`  |

建议先在其他正则测试工具中验证再写入配置。

## 为什么 `webpage-tag` 看到的内容和浏览器不一样？

`webpage-tag` 获取的是**服务端原始 HTML**，
不执行 JavaScript。如果页面用 JS 动态渲染内容，这些内容不会出现。
单页应用（SPA）通常只返回空壳，内容全靠 JS 填充，不适合用 `webpage-tag`。

## `current.db` 和 `local.db` 有什么区别？

- `current.db` — 从各数据源获取到的最新版本
- `local.db` — 你已确认为基线的版本

`list` 命令会显示两者的差异：

```bash
instckr list    # 显示 current 与 local 不一致的软件
```

确认更新后运行 `instckr refresh` 将 `current.db` 同步到 `local.db`。

## 如何跳过某些软件不检查？

```bash
instckr check --exclude-ids "7zip.7zip,vlc.vlc"
```

或者只检查特定软件：

```bash
instckr check --include-ids "firefox.firefox"
```

## 同一个软件可以检查多个频道吗？

可以。每个 channel 可以有自己的数据源配置（或覆盖软件级别的配置）：

```toml
[[softwares]]
id = "example.app"
name = "Example App"

[softwares.sources.github-release]
repo = "owner/repo"

[[softwares.channels]]
name = "stable"
# 继承软件级别的数据源

[[softwares.channels]]
name = "beta"
# channel 级别的数据源覆盖软件级别的
```

## 如何使用 `external-command`？

该源运行一个外部命令，将其 stdout 与 `version-regex` 匹配：

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = 'v(?P<version>.+)'
```

预置脚本在 `tools/scripts/` 目录下。

## GitHub API 返回 401 或被限速

如果仓库是私有的，或者未认证的请求达到速率限制，可以在 source 参数中
添加 API key：

```toml
[softwares.sources.github-release]
api-key = "ghp_xxxxxxxxxxxxxxxxxxxx"
```

该 key 会作为 Bearer token 放在 `Authorization` 头部中。

也可以在环境变量中设置令牌。当 `api-key` 未在配置中指定时会使用它。
变量与优先级与 `gh` CLI 保持一致：

| Host                                      | 顺序                                                                              |
| ----------------------------------------- | --------------------------------------------------------------------------------- |
| github.com、`*.ghe.com`、github.localhost | `GH_TOKEN`，其次 `GITHUB_TOKEN`                                                   |
| 其它（GitHub Enterprise Server）          | `GH_ENTERPRISE_TOKEN`、`GITHUB_ENTERPRISE_TOKEN`，其次 `GH_TOKEN`、`GITHUB_TOKEN` |

`GITHUB_TOKEN` 是 CI 系统默认注入的变量，因此已在工作流中导出它的用户
无需额外配置。空变量视为未设置，所以空的 `GH_TOKEN` 不会遮蔽有效的
`GITHUB_TOKEN`。

```bash
export GITHUB_TOKEN="ghp_xxxxxxxxxxxxxxxxxxxx"   # 或 GH_TOKEN（优先级更高）
instckr check
```

## `repo.lock` 是什么？

当你运行 `instckr check` 等需要读写实例数据的命令时，CLI 会在数据目录中
创建一个 `repo.lock` 文件，里面存放当前进程的 PID。该锁由 drop guard 释放，
因此命令正常结束、报错、panic 或被 Ctrl-C 中断时都会被删除。

但如果进程被强制杀死（`kill -9`、断电，或操作系统层面的崩溃），清理代码
无法执行，该文件**不会**被删除 —— 这正是下面这段手工恢复说明的用途。

如果看到类似下面的错误：

```
repo.lock found (PID 12345) — another instance may be using this directory.
If that PID no longer exists, delete repo.lock and try again.
```

说明另一个 `instckr` 进程正在使用该目录，或者之前的进程遗留下了无效的
lock 文件。请检查 PID 12345 是否仍在运行；如果已经不存在，手动删除
`repo.lock` 后重试。
