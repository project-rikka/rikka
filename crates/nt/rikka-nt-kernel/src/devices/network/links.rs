use super::cards::{self, NetworkCard};
use crate::bytes::{byte, half, short};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

const HEADER_LEN: usize = 16;
const ATTRIBUTE_HEADER_LEN: usize = 4;

#[derive(Clone, Debug, Default)]
pub(super) struct Link {
    pub(super) index: u32,
    pub(super) name: String,
    pub(super) hardware: u16,
    pub(super) flags: u32,
    pub(super) mtu: u32,
    pub(super) state: u8,
    pub(super) has_carrier: bool,
    pub(super) address: Vec<u8>,
    pub(super) permanent_address: Vec<u8>,
    pub(super) counters: Counters,
    pub(super) speed: Option<u64>,
    pub(super) is_wireless: bool,
    pub(super) is_physical: bool,
    pub(super) card: Option<NetworkCard>,
    pub(super) description: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Counters {
    pub(super) received_packets: u64,
    pub(super) sent_packets: u64,
    pub(super) received_bytes: u64,
    pub(super) sent_bytes: u64,
    pub(super) receive_errors: u64,
    pub(super) send_errors: u64,
    pub(super) receive_drops: u64,
    pub(super) send_drops: u64,
    pub(super) received_multicasts: u64,
}

#[derive(Clone, Debug)]
pub(super) struct Local {
    pub(super) index: u32,
    pub(super) address: Vec<u8>,
    pub(super) prefix: u8,
    pub(super) flags: u32,
    pub(super) preferred: u32,
    pub(super) valid: u32,
}

#[derive(Clone, Debug)]
pub(super) struct Route {
    pub(super) index: u32,
    pub(super) to: Vec<u8>,
    pub(super) prefix: u8,
    pub(super) gateway: Option<Vec<u8>>,
    pub(super) metric: u32,
    pub(super) origin: u8,
}

#[derive(Clone, Debug)]
pub(super) struct Neighbour {
    pub(super) index: u32,
    pub(super) address: Vec<u8>,
    pub(super) hardware: Vec<u8>,
    pub(super) state: u16,
    pub(super) is_router: bool,
}

pub(super) fn open(groups: u32) -> io::Result<OwnedFd> {
    let kind = libc::SOCK_RAW | libc::SOCK_CLOEXEC;
    let file = unsafe { libc::socket(libc::AF_NETLINK, kind, libc::NETLINK_ROUTE) };
    if file < 0 {
        return Err(io::Error::last_os_error());
    }
    let file = unsafe { OwnedFd::from_raw_fd(file) };
    let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    address.nl_family = libc::AF_NETLINK as u16;
    address.nl_groups = groups;
    let bound = unsafe {
        libc::bind(
            file.as_raw_fd(),
            (&raw const address).cast(),
            size_of_val(&address) as u32,
        )
    };
    if bound < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

pub(crate) fn send_through(socket: RawFd, family: i32, link: u32) -> io::Result<()> {
    let (level, name) = if family == libc::AF_INET6 {
        (libc::IPPROTO_IPV6, libc::IPV6_UNICAST_IF)
    } else {
        (libc::IPPROTO_IP, libc::IP_UNICAST_IF)
    };
    let link = link.to_be();
    let len = size_of_val(&link) as libc::socklen_t;
    let set = unsafe { libc::setsockopt(socket, level, name, (&raw const link).cast(), len) };
    if set == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub(super) fn receive(file: &OwnedFd, to: &mut [u8]) -> io::Result<usize> {
    let count = unsafe { libc::recv(file.as_raw_fd(), to.as_mut_ptr().cast(), to.len(), 0) };
    usize::try_from(count).map_err(|_| io::Error::last_os_error())
}

fn attributes(mut bytes: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    const KIND_MASK: u16 = 0x3fff;
    std::iter::from_fn(move || {
        let len = usize::from(short(bytes, 0));
        let value = bytes.get(ATTRIBUTE_HEADER_LEN..len)?;
        let kind = short(bytes, 2) & KIND_MASK;
        bytes = bytes.get(len.next_multiple_of(4)..).unwrap_or_default();
        Some((kind, value))
    })
}

fn list(request: u16, family: i32, mut each: impl FnMut(&[u8])) -> io::Result<()> {
    const BODY_LEN: usize = 16;
    const BUFFER_LEN: usize = 64 << 10;
    let file = open(0)?;
    let mut message = Vec::with_capacity(HEADER_LEN + BODY_LEN);
    message.extend(((HEADER_LEN + BODY_LEN) as u32).to_ne_bytes());
    message.extend(request.to_ne_bytes());
    message.extend(((libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16).to_ne_bytes());
    message.extend([0; 8]);
    message.push(family as u8);
    message.resize(HEADER_LEN + BODY_LEN, 0);
    let sent = unsafe { libc::send(file.as_raw_fd(), message.as_ptr().cast(), message.len(), 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0; BUFFER_LEN];
    loop {
        let count = receive(&file, &mut buffer)?;
        let mut rest = &buffer[..count];
        while rest.len() >= HEADER_LEN {
            let len = half(rest, 0) as usize;
            let kind = i32::from(short(rest, 4));
            if kind == libc::NLMSG_DONE {
                return Ok(());
            }
            let Some(body) = rest.get(HEADER_LEN..len) else {
                return Err(io::ErrorKind::InvalidData.into());
            };
            if kind == libc::NLMSG_ERROR {
                return Err(io::Error::from_raw_os_error(-(half(body, 0) as i32)));
            }
            each(body);
            rest = rest.get(len.next_multiple_of(4)..).unwrap_or_default();
        }
    }
}

fn counters(bytes: &[u8]) -> Counters {
    let field = |index: usize| {
        bytes
            .get(index * 8..index * 8 + 8)
            .and_then(|bytes| bytes.try_into().ok())
            .map_or(0, u64::from_ne_bytes)
    };
    Counters {
        received_packets: field(0),
        sent_packets: field(1),
        received_bytes: field(2),
        sent_bytes: field(3),
        receive_errors: field(4),
        send_errors: field(5),
        receive_drops: field(6),
        send_drops: field(7),
        received_multicasts: field(8),
    }
}

pub(super) fn links() -> io::Result<Vec<Link>> {
    const BODY_LEN: usize = 16;
    const PERMANENT_ADDRESS: u16 = 54;
    const MEGA: u64 = 1_000_000;
    let mut found = Vec::new();
    list(libc::RTM_GETLINK, libc::AF_UNSPEC, |body| {
        let mut link = Link {
            hardware: short(body, 2),
            index: half(body, 4),
            flags: half(body, 8),
            has_carrier: true,
            ..Link::default()
        };
        for (kind, value) in attributes(body.get(BODY_LEN..).unwrap_or_default()) {
            match kind {
                libc::IFLA_IFNAME => {
                    let name = value.strip_suffix(&[0]).unwrap_or(value);
                    link.name = String::from_utf8_lossy(name).into_owned();
                }
                libc::IFLA_MTU => link.mtu = half(value, 0),
                libc::IFLA_ADDRESS => link.address = value.to_vec(),
                PERMANENT_ADDRESS => link.permanent_address = value.to_vec(),
                libc::IFLA_OPERSTATE => link.state = byte(value, 0),
                libc::IFLA_CARRIER => link.has_carrier = byte(value, 0) != 0,
                libc::IFLA_STATS64 => link.counters = counters(value),
                _ => {}
            }
        }
        found.push(link);
    })?;
    for link in &mut found {
        let folder = format!("/sys/class/net/{}", link.name);
        link.speed = fs::read_to_string(format!("{folder}/speed"))
            .ok()
            .and_then(|speed| speed.trim().parse::<i64>().ok())
            .and_then(|speed| u64::try_from(speed).ok())
            .map(|speed| speed * MEGA);
        link.is_wireless = fs::exists(format!("{folder}/phy80211")).unwrap_or_default();
        link.is_physical = fs::exists(format!("{folder}/device")).unwrap_or_default();
    }
    cards::describe(&mut found);
    Ok(found)
}

pub(super) fn locals(family: i32) -> io::Result<Vec<Local>> {
    const BODY_LEN: usize = 8;
    let mut found = Vec::new();
    list(libc::RTM_GETADDR, family, |body| {
        let mut local = Local {
            index: half(body, 4),
            address: Vec::new(),
            prefix: byte(body, 1),
            flags: byte(body, 2).into(),
            preferred: u32::MAX,
            valid: u32::MAX,
        };
        for (kind, value) in attributes(body.get(BODY_LEN..).unwrap_or_default()) {
            match kind {
                libc::IFA_LOCAL => local.address = value.to_vec(),
                libc::IFA_ADDRESS if local.address.is_empty() => {
                    local.address = value.to_vec();
                }
                libc::IFA_FLAGS => local.flags = half(value, 0),
                libc::IFA_CACHEINFO => {
                    local.preferred = half(value, 0);
                    local.valid = half(value, 4);
                }
                _ => {}
            }
        }
        found.push(local);
    })?;
    Ok(found)
}

pub(super) fn routes(family: i32) -> io::Result<Vec<Route>> {
    const BODY_LEN: usize = 12;
    let address_len = if family == libc::AF_INET { 4 } else { 16 };
    let mut found = Vec::new();
    list(libc::RTM_GETROUTE, family, |body| {
        let table = byte(body, 4);
        let kind = byte(body, 7);
        let is_wanted = matches!(
            kind,
            libc::RTN_UNICAST | libc::RTN_LOCAL | libc::RTN_BROADCAST | libc::RTN_MULTICAST
        );
        if !is_wanted || !matches!(table, libc::RT_TABLE_MAIN | libc::RT_TABLE_LOCAL) {
            return;
        }
        let mut route = Route {
            index: 0,
            to: vec![0; address_len],
            prefix: byte(body, 1),
            gateway: None,
            metric: 0,
            origin: byte(body, 5),
        };
        for (kind, value) in attributes(body.get(BODY_LEN..).unwrap_or_default()) {
            match kind {
                libc::RTA_DST => route.to = value.to_vec(),
                libc::RTA_OIF => route.index = half(value, 0),
                libc::RTA_GATEWAY => route.gateway = Some(value.to_vec()),
                libc::RTA_PRIORITY => route.metric = half(value, 0),
                _ => {}
            }
        }
        if route.index != 0 {
            found.push(route);
        }
    })?;
    Ok(found)
}

pub(super) fn neighbours(family: i32) -> io::Result<Vec<Neighbour>> {
    const BODY_LEN: usize = 12;
    let mut found = Vec::new();
    list(libc::RTM_GETNEIGH, family, |body| {
        let mut neighbour = Neighbour {
            index: half(body, 4),
            state: short(body, 8),
            is_router: byte(body, 10) & libc::NTF_ROUTER != 0,
            address: Vec::new(),
            hardware: Vec::new(),
        };
        for (kind, value) in attributes(body.get(BODY_LEN..).unwrap_or_default()) {
            match kind {
                libc::NDA_DST => neighbour.address = value.to_vec(),
                libc::NDA_LLADDR => neighbour.hardware = value.to_vec(),
                _ => {}
            }
        }
        if neighbour.address.iter().any(|byte| *byte != 0) {
            found.push(neighbour);
        }
    })?;
    Ok(found)
}
