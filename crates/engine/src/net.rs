//! 네트워크 정책 보조: 주소가 이 PC인지 판정한다.

/// `http://user@host:port/path` 에서 host만 뽑는다. 사용자 정보(user@)에 속지 않는다.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit('@').next()?; // 마지막 @ 뒤가 진짜 호스트
    if let Some(stripped) = auth.strip_prefix('[') {
        return stripped.split(']').next().map(|s| s.to_lowercase());
    }
    let host = auth.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host.to_lowercase())
    }
}

pub fn is_local_url(url: &str) -> bool {
    let Some(h) = host_of(url) else { return false };
    if h == "localhost" || h.ends_with(".localhost") || h == "::1" || h == "0.0.0.0" {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback();
    }
    if let Ok(ip) = h.parse::<std::net::Ipv6Addr>() {
        return ip.is_loopback();
    }
    false
}

pub fn is_http_url(url: &str) -> bool {
    let l = url.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}
