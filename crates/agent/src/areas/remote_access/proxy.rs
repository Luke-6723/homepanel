//! Whether VPN devices can open the panel through the reverse proxy.

use std::{fs, net::IpAddr, path::Path, time::Duration};

use homepanel_protocol::areas::remote_access::ProxyAccess;

use super::targets::run;
use crate::command;

const WEB_SETTINGS: &str = "/etc/homepanel/web.env";
const ORIGIN: &str = "HOMEPANEL_ORIGIN=";
const NGINX_UNIT: &str = "nginx.service";
const TIMEOUT: Duration = Duration::from_secs(5);

/// The server's own nginx, whose configuration homepanel can add to. It may be installed
/// while another proxy serves the panel, and one in a container does not count.
pub fn is_nginx_running() -> bool {
    run("systemctl", &["is-active", "--quiet", NGINX_UNIT]).is_ok()
}

/// Opens the panel as a device would: from an address in the VPN's range, at the address
/// where the proxy listens. This works with every proxy.
pub fn try_as_device(vpn_address: IpAddr, server_address: IpAddr) -> ProxyAccess {
    let settings = fs::read_to_string(Path::new(WEB_SETTINGS)).unwrap_or_default();
    let Some(origin) = panel_origin(&settings) else {
        return ProxyAccess::Unknown;
    };
    let connect_to = format!("::{}:", url_host(server_address));

    // Only the status counts, so the certificate does not matter.
    let status = command::run(
        "curl",
        &[
            "--silent",
            "--insecure",
            "--noproxy",
            "*",
            "--max-time",
            "3",
            "--interface",
            &vpn_address.to_string(),
            "--connect-to",
            &connect_to,
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}",
            origin,
        ],
        TIMEOUT,
    );

    access_from_status(status.unwrap_or_default().trim())
}

pub fn panel_origin(settings: &str) -> Option<&str> {
    let origin = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix(ORIGIN))?;
    let is_address = origin.starts_with("https://") || origin.starts_with("http://");

    is_address.then_some(origin)
}

pub fn access_from_status(status: &str) -> ProxyAccess {
    match status {
        "200" => ProxyAccess::Open,
        "403" => ProxyAccess::Refused,
        _ => ProxyAccess::Unknown,
    }
}

fn url_host(address: IpAddr) -> String {
    match address {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => format!("[{address}]"),
    }
}
