use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::{Host, Url};

use crate::error::{Error, Result};

#[derive(Debug, thiserror::Error)]
#[error("{0} is not a public address")]
pub(crate) struct Private(pub(crate) String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Reach {
    #[default]
    Anywhere,
    Public,
}

impl Reach {
    pub(crate) fn admits(self, url: &Url) -> Result<(), Private> {
        let address = match (self, url.host()) {
            (Reach::Anywhere, _) | (Reach::Public, Some(Host::Domain(_)) | None) => return Ok(()),
            (Reach::Public, Some(Host::Ipv4(address))) => IpAddr::V4(address),
            (Reach::Public, Some(Host::Ipv6(address))) => IpAddr::V6(address),
        };
        match is_public_address(address) {
            true => Ok(()),
            false => Err(Private(address.to_string())),
        }
    }
}

impl From<Private> for Error {
    fn from(private: Private) -> Error {
        Error::PrivateAddress(private.0)
    }
}

#[derive(Debug)]
pub(crate) struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let public: Vec<SocketAddr> = found
                .filter(|address| is_public_address(address.ip()))
                .collect();
            match public.is_empty() {
                true => Err(Private(name.as_str().to_owned()).into()),
                false => Ok(Box::new(public.into_iter()) as Addrs),
            }
        })
    }
}

/// Whether `address` is one of the public Internet, rather than a loopback, private, link-local,
/// multicast or reserved one. IPv6 addresses that carry an IPv4 address are judged by it.
#[must_use]
pub fn is_public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => match embedded(address) {
            Some(inner) => is_public_v4(inner),
            None => is_public_v6(address),
        },
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || address.is_multicast()
        || first == 0
        || first >= 240
        || (first == 100 && (64..128).contains(&second))
        || (first == 192 && second == 0 && third == 0)
        || (first == 198 && (18..20).contains(&second)))
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let [first, second, ..] = address.segments();
    (0x2000..0x4000).contains(&first) && !(first == 0x2001 && matches!(second, 0 | 0xdb8))
}

fn embedded(address: Ipv6Addr) -> Option<Ipv4Addr> {
    let from = |high: u16, low: u16| Ipv4Addr::from((u32::from(high) << 16) | u32::from(low));
    match address.segments() {
        [0, 0, 0, 0, 0, 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
            Some(from(high, low))
        }
        [0x2002, high, low, ..] => Some(from(high, low)),
        _ => None,
    }
}
