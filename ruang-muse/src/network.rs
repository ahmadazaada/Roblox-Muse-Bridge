use crate::store::Result;
use windows_sys::Win32::NetworkManagement::{
    IpHelper::{FreeMibTable, GetIfTable2, IF_TYPE_TUNNEL},
    Ndis::IfOperStatusUp,
};

pub fn proxy(raw: &str) -> Result<String> {
    if raw.is_empty() {
        return Ok(String::new());
    }
    const ERROR: &str = "Gunakan http://host:port atau socks5://host:port tanpa sandi.";
    let (scheme, hostport) = raw.split_once("://").ok_or(ERROR)?;
    if !matches!(scheme, "http" | "socks5") || raw.len() > 260 {
        return Err(ERROR);
    }
    let (host, port) = hostport.rsplit_once(':').ok_or(ERROR)?;
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        || !port.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(ERROR);
    }
    let port = port.parse::<u16>().map_err(|_| ERROR)?;
    if port == 0 {
        return Err(ERROR);
    }
    let url = tauri::Url::parse(raw).map_err(|_| ERROR)?;
    if url.host_str().is_none() || url.username() != "" || url.password().is_some() {
        return Err(ERROR);
    }
    Ok(format!("{scheme}://{host}:{port}"))
}

pub fn interfaces() -> Result<Vec<String>> {
    let mut table = std::ptr::null_mut();
    // The OS owns a variable-length array until FreeMibTable is called.
    unsafe {
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return Err("Adaptor Windows tidak dapat dibaca.");
        }
        let count = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table)
                .cast::<windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(),
            count,
        );
        let mut result = vec![];
        for row in rows {
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            let name = String::from_utf16_lossy(&row.Description)
                .trim_end_matches('\0')
                .to_owned();
            let lower = name.to_ascii_lowercase();
            if row.Type == IF_TYPE_TUNNEL
                || [
                    "vpn",
                    "wireguard",
                    "wintun",
                    "tailscale",
                    "openvpn",
                    "zerotier",
                    "cloudflare warp",
                    "tunnel",
                    "tap-windows",
                ]
                .iter()
                .any(|n| lower.contains(n))
            {
                result.push(name);
            }
        }
        FreeMibTable(table.cast());
        Ok(result)
    }
}

#[test]
fn accepts_only_explicit_proxy_host_and_port() {
    assert_eq!(
        proxy("socks5://localhost:1080").unwrap(),
        "socks5://localhost:1080"
    );
    for s in [
        "http://user:pass@host:80",
        "https://host:443",
        "socks5://hi:0",
        "http://host:80 --foo",
        "http://host:8080/path",
        "http://host:80?query",
        "http://host:80;bad",
    ] {
        assert!(proxy(s).is_err());
    }
}
