use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, UdpSocket};
use std::os::fd::{AsFd, AsRawFd};
use std::time::{Duration, Instant};

use rikka_nt_abi::NtStatus;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use super::links::{self, Link, Neighbour};
use super::tables::{self, Module, Row};

const PATIENCE: Duration = Duration::from_secs(1);
const ANY_PORT: u16 = 9;

fn known(module: Module, link: &Link, address: &[u8]) -> Result<Option<Neighbour>, NtStatus> {
    let neighbours = links::neighbours(module.family()).map_err(|error| tables::failed(&error))?;
    Ok(neighbours.into_iter().find(|neighbour| {
        let is_lost = matches!(neighbour.state, libc::NUD_FAILED | libc::NUD_INCOMPLETE);
        neighbour.index == link.index
            && neighbour.address == address
            && !neighbour.hardware.is_empty()
            && !is_lost
    }))
}

fn ask(module: Module, link: &Link, address: &[u8]) -> Option<()> {
    let (own, to): (IpAddr, SocketAddr) = match address.len() {
        4 => {
            let address = Ipv4Addr::from(<[u8; 4]>::try_from(address).ok()?);
            (Ipv4Addr::UNSPECIFIED.into(), (address, ANY_PORT).into())
        }
        _ => {
            let address = Ipv6Addr::from(<[u8; 16]>::try_from(address).ok()?);
            let to = SocketAddrV6::new(address, ANY_PORT, 0, link.index);
            (Ipv6Addr::UNSPECIFIED.into(), to.into())
        }
    };
    let socket = UdpSocket::bind((own, 0)).ok()?;
    links::send_through(socket.as_raw_fd(), module.family(), link.index).ok()?;
    socket.send_to(&[], to).ok().map(drop)
}

fn wait(news: impl AsFd, end: Instant) -> bool {
    let left = end.saturating_duration_since(Instant::now());
    let left = Timespec::try_from(left).ok();
    let mut watched = [PollFd::new(&news, PollFlags::IN)];
    rustix::io::retry_on_intr(|| poll(&mut watched, left.as_ref())).is_ok_and(|ready| ready > 0)
}

pub(super) fn resolve(module: Module, key: &[u8]) -> Result<Row, NtStatus> {
    const ADDRESS_AT: usize = 0x10;
    let address_len = if module == Module::Internet4 { 4 } else { 16 };
    let address = key.get(ADDRESS_AT..ADDRESS_AT + address_len);
    let address = address.ok_or(NtStatus::INVALID_PARAMETER)?;
    let links = links::links().map_err(|error| tables::failed(&error))?;
    let wanted = &key[..size_of::<u64>()];
    let link = links
        .iter()
        .find(|link| tables::luid(link).to_le_bytes() == wanted)
        .ok_or(NtStatus::NOT_FOUND)?;
    let news = links::open(libc::RTMGRP_NEIGH as u32).map_err(|error| tables::failed(&error))?;
    let end = Instant::now() + PATIENCE;
    let mut message = vec![0; 32 << 10];
    let mut is_asked = false;
    loop {
        if let Some(neighbour) = known(module, link, address)? {
            let reached = Neighbour {
                state: libc::NUD_REACHABLE,
                ..neighbour
            };
            return Ok(tables::neighbour_row(link, &reached));
        }
        if !is_asked {
            ask(module, link, address).ok_or(NtStatus::HOST_UNREACHABLE)?;
            is_asked = true;
        }
        if !wait(&news, end) || links::receive(&news, &mut message).is_err() {
            return Err(NtStatus::HOST_UNREACHABLE);
        }
    }
}
