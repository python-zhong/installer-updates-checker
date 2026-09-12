use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;

use instckr_core::BROWSER_UA;

/// Whether an address is safe for the Selector Extractor to fetch.
///
/// The extractor is handed a URL by the user, but the URL can also come from a
/// scraped page, so without this check the webview-side of the app could be
/// steered into reaching services that are only reachable from the machine:
/// `http://127.0.0.1:…`, a router on `192.168.…`, a cloud metadata endpoint on
/// `169.254.169.254`, or IPv6 `::1`.
///
/// Loopback, link-local, private and unspecified ranges are refused. Public
/// addresses are allowed — the whole point of the tool is fetching vendor pages,
/// so an allowlist of hosts would break it.
fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    !(ip.is_loopback()            // 127.0.0.0/8
        || ip.is_private()        // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local()     // 169.254.0.0/16 — includes cloud metadata
        || ip.is_unspecified()    // 0.0.0.0
        || ip.is_broadcast()      // 255.255.255.255
        || ip.is_documentation()
        || a == 0                 // 0.0.0.0/8 "this network"
        || (a == 100 && (64..=127).contains(&b))  // 100.64/10 carrier-grade NAT
        || (a == 192 && b == 0)   // 192.0.0/24 protocol assignments
        || (a == 198 && (b == 18 || b == 19))     // 198.18/15 benchmarking
        || a >= 240) // 240/4 reserved, includes 255.255.255.255
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    // IPv4-mapped (::ffff:a.b.c.d) and IPv4-compatible addresses must be judged
    // by their embedded IPv4 address, otherwise ::ffff:127.0.0.1 slips through.
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    !(ip.is_loopback()             // ::1
        || ip.is_unspecified()     // ::
        || ip.is_unique_local()    // fc00::/7
        || ip.is_unicast_link_local() // fe80::/10
        || ip.is_multicast()
        // 64:ff9b::/96 NAT64 and 2002::/16 6to4 tunnel IPv4 inside.
        || ip.segments()[0] == 0x2002
        || (ip.segments()[0] == 0x0064 && ip.segments()[1] == 0xff9b))
}

/// A resolver that refuses to hand back non-public addresses.
///
/// Filtering at resolution time — rather than only parsing the URL up front —
/// also covers hostnames that resolve to an internal address (including DNS
/// rebinding) and every hop of a redirect chain, because the client resolves
/// each new connection through this same resolver.
#[derive(Debug)]
struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs = tokio::task::spawn_blocking(move || {
                // Port 0: reqwest replaces it with the scheme's default.
                (host.as_str(), 0u16)
                    .to_socket_addrs()
                    .map(|it| it.collect::<Vec<_>>())
            })
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?;

            let allowed: Vec<SocketAddr> =
                addrs.into_iter().filter(|a| is_public_ip(a.ip())).collect();
            if allowed.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "refusing to connect: host resolves only to non-public addresses",
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

/// Reject URLs that cannot be fetched or that point at local services.
fn validate_fetch_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("Invalid URL '{url}': {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "Only http and https URLs can be fetched, got '{}'",
            parsed.scheme()
        ));
    }
    // A literal IP is checked here so the error is immediate and clear; names
    // are checked by PublicOnlyResolver once they resolve.
    if let Some(host) = parsed.host_str() {
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = bare.parse::<IpAddr>()
            && !is_public_ip(ip)
        {
            return Err(format!(
                "Refusing to fetch '{host}': it is not a public address"
            ));
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub struct FetchHtmlResult {
    pub html: String,
    pub http_error: Option<String>,
}

#[derive(Serialize)]
pub struct OpenFileResult {
    pub html: String,
    pub path: String,
}

#[tauri::command]
pub async fn fetch_html(
    url: String,
    custom_headers: Option<HashMap<String, String>>,
) -> Result<FetchHtmlResult, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
    );
    headers.insert("User-Agent", HeaderValue::from_static(BROWSER_UA));

    if let Some(ch) = custom_headers {
        for (k, v) in ch {
            let name = HeaderName::from_bytes(k.as_bytes())
                .map_err(|e| format!("Invalid header name '{k}': {e}"))?;
            headers.insert(
                name,
                HeaderValue::from_str(&v)
                    .map_err(|e| format!("Invalid header value for '{k}': {e}"))?,
            );
        }
    }

    validate_fetch_url(&url)?;

    let client = reqwest::Client::builder()
        // Refuses internal addresses on every connection, including redirects.
        .dns_resolver(PublicOnlyResolver)
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp = client
        .get(&url)
        .headers(headers)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();

    if !status.is_success() {
        Ok(FetchHtmlResult {
            html: body,
            http_error: Some(format!("HTTP {status}")),
        })
    } else {
        Ok(FetchHtmlResult {
            html: body,
            http_error: None,
        })
    }
}

#[tauri::command]
pub async fn open_file_dialog(app: tauri::AppHandle) -> Result<Option<OpenFileResult>, String> {
    use tauri_plugin_dialog::DialogExt;

    let file = app
        .dialog()
        .file()
        .add_filter("HTML", &["html", "htm"])
        .blocking_pick_file();

    match file {
        Some(path) => {
            let path_buf = path.into_path().map_err(|e| e.to_string())?;
            let path_str = path_buf.to_string_lossy().to_string();
            let content = std::fs::read_to_string(&path_buf).map_err(|e| e.to_string())?;
            Ok(Some(OpenFileResult {
                html: content,
                path: path_str,
            }))
        }
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_and_private_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "127.1.2.3",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.1",
            "169.254.169.254", // cloud metadata
            "0.0.0.0",
            "100.64.0.1", // carrier-grade NAT
            "198.18.0.1", // benchmarking range
        ] {
            assert!(
                !is_public_ip(ip.parse().unwrap()),
                "{ip} must not be treated as public"
            );
        }
    }

    #[test]
    fn ipv6_internal_addresses_are_refused() {
        for ip in ["::1", "::", "fc00::1", "fd12:3456::1", "fe80::1", "2002::1"] {
            assert!(
                !is_public_ip(ip.parse().unwrap()),
                "{ip} must not be treated as public"
            );
        }
    }

    /// IPv4-mapped IPv6 must be judged by the IPv4 address it carries, or
    /// `::ffff:127.0.0.1` becomes a way around the check.
    #[test]
    fn ipv4_mapped_ipv6_is_judged_as_ipv4() {
        for ip in [
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            assert!(
                !is_public_ip(ip.parse().unwrap()),
                "{ip} must not be treated as public"
            );
        }
    }

    #[test]
    fn public_addresses_are_allowed() {
        for ip in ["1.1.1.1", "8.8.8.8", "93.184.216.34", "2606:4700::1111"] {
            assert!(
                is_public_ip(ip.parse().unwrap()),
                "{ip} should be fetchable"
            );
        }
    }

    #[test]
    fn url_validation_rejects_non_http_schemes() {
        assert!(validate_fetch_url("file:///etc/passwd").is_err());
        assert!(validate_fetch_url("ftp://example.com/x").is_err());
        assert!(validate_fetch_url("data:text/html,hi").is_err());
    }

    #[test]
    fn url_validation_rejects_internal_literals_up_front() {
        assert!(validate_fetch_url("http://127.0.0.1:8080/").is_err());
        assert!(validate_fetch_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_fetch_url("http://[::1]:3000/").is_err());
    }

    #[test]
    fn url_validation_accepts_ordinary_public_urls() {
        assert!(validate_fetch_url("https://example.com/page").is_ok());
        assert!(validate_fetch_url("http://93.184.216.34/").is_ok());
    }

    #[test]
    fn url_validation_rejects_garbage() {
        assert!(validate_fetch_url("not a url").is_err());
        assert!(validate_fetch_url("").is_err());
    }
}
