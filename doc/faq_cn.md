# 常见问题

## 为什么访问某些网站（如 MySQL 下载页）返回 403？

一些网站使用 CDN 反爬服务（如 Akamai），它们会检查 `User-Agent` 头部和 TLS 指纹
来判断是否拦截请求。

默认情况下，`webpage-*` 和 `fixed-link` 源会发送浏览器风格的 User-Agent：

```
Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36
```

如果设置了 `no-browser-ua = true`，则发送：

```
instckr/0.0.1
```

如果两个都被拦截，可以通过 `headers` 参数覆盖 User-Agent：

```toml
[softwares.sources.params.headers]
User-Agent = "curl/8.19.0"
```

这样设置是跨平台有效的，因为只改变了头部值，TLS 栈仍然是平台原生实现的
（Windows 用 schannel、macOS 用 SecureTransport、Linux 用 OpenSSL），
与各平台上 `curl` 使用的 TLS 栈一致，不会被指纹检测标记为不匹配。

**为什么不默认用 curl 风格的 User-Agent？** 有些网站会拦截非浏览器 UA，
所以默认使用浏览器 UA 是最佳折中方案。

## instckr 使用什么 TLS 库？

`reqwest` 使用默认的 `native-tls` 后端：
- **Windows**: schannel
- **macOS**: SecureTransport
- **Linux**: OpenSSL

这通常比 `rustls` 更好，因为：
- 复用系统证书存储（无需管理 CA 包）
- 不同平台有不同的 TLS 指纹，反爬系统更难标记
- rustls 在所有平台上指纹完全一致，容易被识别

## 应该设置 `no-browser-ua = true` 吗？

仅当网站明确拒绝浏览器 User-Agent 时才需要。大多数情况下默认（浏览器 UA）
效果更好，因为：

- 很多 CDN 和 WAF 期望看到 `Mozilla/5.0` 前缀
- `instckr/0.0.1` 容易被拦截

此选项适用于那些对浏览器和其他客户端返回不同内容的网站。

## CSS 选择器不匹配，如何调试？

现在错误信息会指出复合选择器（按 ` > ` 分隔）的哪一部分失败了。例如：

```
selector 'div > .version > span' did not match:
  part 1  'div'  — matched (3)
  part 2  '.version'  — no match ✗
```

这能精确告诉你链条在哪里断开的。也可以用
[selector-extractor](../tools/selector-extractor) GUI 工具
直观地探索页面 HTML 结构并生成有效的选择器。

## 如何提前验证选择器是否有效？

启动 selector-extractor：

```bash
cd tools/selector-extractor
npm install
npm start
```

输入 URL，在源码视图中点击目标元素，复制生成的选择器。该工具发送的 HTTP
请求与 `webpage-tag` 一致，渲染原始 HTML（不执行 JavaScript）。

## 可以添加自定义 HTTP 头部吗？

可以。所有 HTTP 源类型（`webpage-tag`、`webpage-text`、`fixed-link`）
都支持 `headers` 配置：

```toml
[softwares.sources.params.headers]
Referer = "https://example.com"
Cookie = "session=abc123"
```

自定义头部会覆盖默认值（如果指定了 `Accept` 或 `User-Agent` 的话）。

## 如何编写正确的 `version-regex`？

正则中必须包含名为 `version` 的捕获组 `(?P<version>...)`。示例：

| 源文本 | 正则 | 匹配结果 |
|---|---|---|
| `v1.2.3` | `v(?P<version>.+)` | `1.2.3` |
| `Version 4.5.6` | `Version (?P<version>[0-9.]+)` | `4.5.6` |
| `file-1.2.3-x64.exe` | `file-(?P<version>[0-9.]+)` | `1.2.3` |

建议先在其他正则测试工具中验证再写入配置。

## 为什么 `webpage-tag` 看到的内容和浏览器不一样？

`webpage-tag`（以及 selector-extractor）获取的是**服务端原始 HTML**，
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

[softwares.sources.params]
# 共享配置

[[softwares.sources]]
source = "github-release"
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
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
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
[softwares.sources.params]
api-key = "ghp_xxxxxxxxxxxxxxxxxxxx"
```

该 key 会作为 Bearer token 放在 `Authorization` 头部中。

也可以设置 `GH_TOKEN` 环境变量。当 `api-key` 未在配置中指定时，
会自动回退到环境变量：

```bash
export GH_TOKEN="ghp_xxxxxxxxxxxxxxxxxxxx"
instckr check
```
