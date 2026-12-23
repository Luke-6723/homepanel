//! Says when the kernel changes one of homepanel's interfaces or its routing rules.

use std::{io, os::fd::OwnedFd, sync::Arc, thread};

use rustix::{
    io::Errno,
    net::{
        AddressFamily, RecvFlags, SocketFlags, SocketType, bind, netlink::SocketAddrNetlink, recv,
        socket_with,
    },
};
use tokio::sync::Notify;

use super::network::NAME_PREFIX;

/// Bits for the groups `RTNLGRP_LINK`, `RTNLGRP_IPV4_RULE` and `RTNLGRP_IPV6_RULE`.
const GROUPS: u32 = 1 | 1 << 7 | 1 << 18;
const MESSAGE_CAPACITY: usize = 16 * 1024;

/// Several changes in a row may count as one. The thread sleeps in between, and runs as
/// long as the agent.
pub fn watch() -> io::Result<Arc<Notify>> {
    let socket = socket_with(
        AddressFamily::NETLINK,
        SocketType::RAW,
        SocketFlags::CLOEXEC,
        // Protocol 0 is `NETLINK_ROUTE`.
        None,
    )?;
    bind(&socket, &SocketAddrNetlink::new(0, GROUPS))?;

    let changed = Arc::new(Notify::new());
    // The interface may have started before the agent did.
    changed.notify_one();
    let notify = Arc::clone(&changed);
    thread::Builder::new()
        .name("vpn-events".to_owned())
        .spawn(move || {
            let error = pass_on(&socket, &notify);
            tracing::error!("changes to the remote access interface go unseen: {error}");
        })?;

    Ok(changed)
}

fn pass_on(socket: &OwnedFd, changed: &Notify) -> Errno {
    let mut message = vec![0; MESSAGE_CAPACITY];

    loop {
        match recv(socket, &mut message[..], RecvFlags::empty()) {
            Ok((length, _)) if !is_about_own_interface(&message[..length]) => {}
            // Too many at once, so some were lost.
            Ok(_) | Err(Errno::NOBUFS) => changed.notify_one(),
            Err(Errno::INTR) => {}
            Err(error) => return error,
        }
    }
}

/// Every message about an interface or its rules holds the name as plain text.
fn is_about_own_interface(message: &[u8]) -> bool {
    message
        .windows(NAME_PREFIX.len())
        .any(|part| part == NAME_PREFIX.as_bytes())
}
