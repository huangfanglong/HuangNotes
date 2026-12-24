//! Gets a picture from the web, for text that was pasted with its pictures.
//!
//! The address comes from someone else's page. On a server it must not become
//! a way to look at machines behind it, so only public addresses are allowed.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use huangnotes_core::FileInfo;
use reqwest::header::{CONTENT_TYPE, LOCATION};
use reqwest::{Client, Url, redirect};

use crate::App;
use crate::error::{CallError, Result};

const LARGEST: u64 = 100 << 20;

pub async fn fetch(app: &Arc<App>, address: &str) -> Result<FileInfo> {
    let failed = || CallError::invalid("The picture couldn't be fetched.");
    let mut url = Url::parse(address).map_err(|_| failed())?;
    // Each redirect is checked like the first address.
    for _ in 0..6 {
        let response = get(&url).await?;
        if response.status().is_redirection() {
            let next = response.headers().get(LOCATION).and_then(|l| l.to_str().ok()).ok_or_else(failed)?;
            url = url.join(next).map_err(|_| failed())?;
            continue;
        }
        let kind = response.headers().get(CONTENT_TYPE).and_then(|t| t.to_str().ok()).unwrap_or_default();
        let media = ["image/", "video/", "audio/"].iter().any(|m| kind.starts_with(m));
        if !response.status().is_success() || !media || response.content_length().is_some_and(|n| n > LARGEST) {
            return Err(failed());
        }
        let name = url.path_segments().and_then(|mut s| s.next_back()).unwrap_or("picture").to_owned();
        let mut upload = app.lib.upload(&name)?;
        let mut body = response.bytes_stream();
        let mut size = 0;
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|_| failed())?;
            size += chunk.len() as u64;
            if size > LARGEST {
                return Err(CallError::invalid("The file is too large to fetch."));
            }
            upload.write(&chunk)?;
        }
        return Ok(tokio::task::spawn_blocking(move || upload.finish()).await.map_err(|_| failed())??);
    }
    Err(failed())
}

async fn get(url: &Url) -> Result<reqwest::Response> {
    let refused = || CallError::invalid("That address can't be reached from here.");
    let host = url.host_str().filter(|_| matches!(url.scheme(), "http" | "https")).ok_or_else(refused)?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|_| refused())?
        .filter(|a| is_public(a.ip()))
        .collect();
    if addresses.is_empty() {
        return Err(refused());
    }
    // Connects to the addresses just checked, whatever the name says next.
    let client = Client::builder()
        .redirect(redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .no_proxy()
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0")
        .build()
        .map_err(|_| refused())?;
    client.get(url.clone()).send().await.map_err(|_| refused())
}

fn is_public(ip: IpAddr) -> bool {
    let v4 = |ip: Ipv4Addr| {
        let [a, b, ..] = ip.octets();
        !(ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_broadcast()
            || ip.is_documentation()
            || ip.is_multicast()
            || a == 0
            || a >= 240
            || (a == 100 && (64..128).contains(&b))
            || (a == 198 && (18..20).contains(&b)))
    };
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => v4(ip),
            None => {
                let first = ip.segments()[0];
                // 2000::/3 holds all addresses in public use; 6to4 and Teredo
                // inside it can lead back to private ones.
                first & 0xe000 == 0x2000 && first != 0x2002 && !(first == 0x2001 && ip.segments()[1] == 0)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_public_addresses() {
        for ip in ["1.1.1.1", "93.184.216.34", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "10.0.0.8",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "2002:7f00:1::",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }
}
