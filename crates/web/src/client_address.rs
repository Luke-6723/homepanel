use std::{
    convert::Infallible,
    net::{IpAddr, SocketAddr},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};

const PROXY_HEADER: &str = "x-real-ip";

pub struct ClientAddress(pub IpAddr);

impl<S: Sync> FromRequestParts<S> for ClientAddress {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::from([0, 0, 0, 0]), |info| info.0.ip());

        Ok(Self(resolve(peer, &parts.headers)))
    }
}

/// Only a proxy on this machine may say who the client is.
fn resolve(peer: IpAddr, headers: &HeaderMap) -> IpAddr {
    if !peer.is_loopback() {
        return peer;
    }

    let mut values = headers.get_all(PROXY_HEADER).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return peer;
    };

    value
        .to_str()
        .ok()
        .and_then(|text| text.parse::<IpAddr>().ok())
        .map_or(peer, |address| address.to_canonical())
}
