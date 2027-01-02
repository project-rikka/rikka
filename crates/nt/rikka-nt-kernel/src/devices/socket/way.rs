use std::os::fd::RawFd;

use rikka_nt_abi::NtStatus;

use super::address::Address;
use super::options;
use crate::devices::network::Resolver;

const DOMAIN_PORT: u16 = 53;

fn is_resolver_of_host(address: &Address) -> bool {
    let place = address.of_internet();
    place.is_some_and(|(address, port)| port == DOMAIN_PORT && Resolver::read().is_at(address))
}

pub(super) fn link_to_resolver(socket: RawFd, address: &Address) -> Result<Option<u32>, NtStatus> {
    if !is_resolver_of_host(address) {
        return Ok(None);
    }
    options::sending_link(socket).map(|link| Some(link).filter(|link| *link != 0))
}

#[must_use]
pub(super) struct Way {
    socket: RawFd,
    bound_to: Option<u32>,
}

impl Way {
    pub(super) fn to(socket: RawFd, address: &Address) -> Result<Self, NtStatus> {
        let bound_to = link_to_resolver(socket, address)?;
        if bound_to.is_some() {
            options::send_through(socket, 0)?;
        }
        Ok(Self { socket, bound_to })
    }

    pub(super) fn keep(mut self) {
        self.bound_to = None;
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        if let Some(link) = self.bound_to
            && let Err(status) = options::send_through(self.socket, link)
        {
            tracing::debug!(%status, link, "failed to bind socket to link again");
        }
    }
}
