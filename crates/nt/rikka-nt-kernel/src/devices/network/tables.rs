use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::AsRawFd as _;

use rikka_nt_abi::{Guid, NtStatus};

use super::links::{self, Link, Local, Neighbour, Route};
use super::sockets;
use crate::services::Fields;
use crate::session::Session;
use crate::text::to_utf16_bytes;

const FOR_EVER: u32 = u32::MAX;
pub(super) const COMPARTMENT: u32 = 1;
pub(super) const INTERNET_INTERFACES: u64 = 7;
const INTERFACE_METRIC: u32 = 25;
const LOOPBACK_METRIC: u32 = 75;
const COMPARTMENT_GUID: [u8; 16] = Guid::new("b1062982-2b18-4b4f-b3d5-a78ddb9cdd49").0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Module {
    Internet4,
    Internet6,
    Udp,
    Tcp,
    Interfaces,
}

const REST_OF_GUID: [u8; 15] = [
    0x4a, 0x00, 0xeb, 0x1a, 0x9b, 0xd4, 0x11, 0x91, 0x23, 0x00, 0x50, 0x04, 0x77, 0x59, 0xbc,
];

impl Module {
    const ALL: [Self; 5] = [
        Self::Internet4,
        Self::Internet6,
        Self::Udp,
        Self::Tcp,
        Self::Interfaces,
    ];

    pub(super) fn to_guid(self) -> [u8; 16] {
        let mut guid = [0; 16];
        guid[0] = match self {
            Self::Internet4 => 0x00,
            Self::Internet6 => 0x01,
            Self::Udp => 0x02,
            Self::Tcp => 0x03,
            Self::Interfaces => 0x11,
        };
        guid[1..].copy_from_slice(&REST_OF_GUID);
        guid
    }

    pub(super) fn from_guid(guid: [u8; 16]) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|module| module.to_guid() == guid)
    }

    pub(super) fn family(self) -> i32 {
        if self == Self::Internet6 {
            libc::AF_INET6
        } else {
            libc::AF_INET
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Settable,
    Changing,
    Fixed,
}

impl Group {
    pub(super) fn number(self) -> u16 {
        match self {
            Self::Settable => 0,
            Self::Changing => 1,
            Self::Fixed => 2,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Row {
    pub(super) key: Vec<u8>,
    pub(super) settable: Vec<u8>,
    pub(super) changing: Vec<u8>,
    pub(super) fixed: Vec<u8>,
}

impl Row {
    pub(super) fn group(&self, group: Group) -> &[u8] {
        match group {
            Group::Settable => &self.settable,
            Group::Changing => &self.changing,
            Group::Fixed => &self.fixed,
        }
    }
}

pub(super) fn kind_of(link: &Link) -> u16 {
    const ETHERNET: u16 = 6;
    const LOOPBACK: u16 = 24;
    const VIRTUAL: u16 = 53;
    const WIRELESS: u16 = 71;
    match link.hardware {
        libc::ARPHRD_LOOPBACK => LOOPBACK,
        _ if link.is_wireless => WIRELESS,
        libc::ARPHRD_ETHER => ETHERNET,
        _ => VIRTUAL,
    }
}

pub(super) fn is_loopback(link: &Link) -> bool {
    link.hardware == libc::ARPHRD_LOOPBACK
}

pub(super) fn is_up(link: &Link) -> bool {
    link.flags & libc::IFF_UP as u32 != 0 && link.has_carrier
}

pub(super) fn luid(link: &Link) -> u64 {
    const INDEX_SHIFT: u32 = 24;
    const KIND_SHIFT: u32 = 48;
    u64::from(link.index) << INDEX_SHIFT | u64::from(kind_of(link)) << KIND_SHIFT
}

pub(super) fn guid(link: &Link) -> Guid {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0100_0000_0000_0000_0000_013b;
    let hash = link.name.bytes().fold(OFFSET, |hash, byte| {
        (hash ^ u128::from(byte)).wrapping_mul(PRIME)
    });
    let mut guid = hash.to_le_bytes();
    guid[7] = guid[7] & 0x0f | 0x40;
    guid[8] = guid[8] & 0x3f | 0x80;
    Guid(guid)
}

fn alias(link: &Link) -> &str {
    if is_loopback(link) {
        "Loopback Pseudo-Interface 1"
    } else {
        &link.name
    }
}

fn counted(fields: Fields, text: &str) -> Fields {
    const ROOM: usize = 514;
    let mut units = to_utf16_bytes(text);
    units.truncate(ROOM - 2);
    fields
        .short(units.len() as u16)
        .bytes(&units)
        .bytes(&vec![0; ROOM - units.len()])
}

fn hardware_address(fields: Fields, link: &Link, address: &[u8]) -> Fields {
    const ROOM: usize = 32;
    let address = if is_loopback(link) { &[][..] } else { address };
    let len = address.len().min(ROOM);
    fields
        .short(len as u16)
        .bytes(&address[..len])
        .bytes(&vec![0; ROOM - len])
}

fn permanent(link: &Link) -> &[u8] {
    if link.permanent_address.is_empty() {
        &link.address
    } else {
        &link.permanent_address
    }
}

fn operation(link: &Link) -> u32 {
    const DOWN: u32 = 2;
    if is_up(link) { 1 } else { DOWN }
}

fn administration(link: &Link) -> u32 {
    const DOWN: u32 = 2;
    if link.flags & libc::IFF_UP as u32 != 0 {
        1
    } else {
        DOWN
    }
}

fn connection(link: &Link) -> u32 {
    const DISCONNECTED: u32 = 2;
    if link.has_carrier { 1 } else { DISCONNECTED }
}

fn speed(link: &Link) -> u64 {
    const LOOPBACK: u64 = 1_073_741_824;
    const UNKNOWN: u64 = 100_000_000;
    match link.speed {
        Some(speed) => speed,
        None if is_loopback(link) => LOOPBACK,
        None => UNKNOWN,
    }
}

fn identity(link: &Link) -> Fields {
    const POINT_TO_POINT: u32 = 3;
    const BROADCAST: u32 = 2;
    const LOOPBACK: u32 = 1;
    const DEDICATED: u32 = 1;
    let access = match kind_of(link) {
        _ if is_loopback(link) => LOOPBACK,
        _ if link.flags & libc::IFF_POINTOPOINT as u32 != 0 => POINT_TO_POINT,
        _ => BROADCAST,
    };
    counted(Fields::default().half(link.index), &link.description)
        .short(kind_of(link))
        .half(access)
        .half(0)
        .half(DEDICATED)
        .bytes(&guid(link).0)
        .short(link.is_physical.into())
}

fn media(fields: Fields, link: &Link) -> Fields {
    const LOOPBACK: u32 = 17;
    const IP: u32 = 19;
    const NATIVE_WIRELESS: u32 = 9;
    const ETHERNET: u32 = 14;
    let (medium, physical) = match kind_of(link) {
        _ if is_loopback(link) => (LOOPBACK, 0),
        _ if link.is_wireless => (0, NATIVE_WIRELESS),
        _ if link.hardware == libc::ARPHRD_ETHER => {
            (0, if link.is_physical { ETHERNET } else { 0 })
        }
        _ => (IP, 0),
    };
    fields.half(medium).half(physical)
}

fn interface(link: &Link) -> Row {
    const ADDRESS_AT: usize = 0x218;
    const END: usize = 0x444;
    let counters = &link.counters;
    let settable = counted(
        Fields::default()
            .bytes(&COMPARTMENT_GUID)
            .half(administration(link)),
        alias(link),
    )
    .until(ADDRESS_AT);
    let settable = hardware_address(settable, link, &link.address).until(END);
    let changing = Fields::default()
        .half(operation(link))
        .half(0)
        .half(connection(link))
        .half(0)
        .half(link.mtu)
        .word(speed(link))
        .word(speed(link))
        .word(0)
        .word(0)
        .word(0)
        .word(counters.receive_drops)
        .word(counters.receive_errors)
        .word(counters.received_bytes)
        .word(
            counters.received_packets - counters.received_multicasts.min(counters.received_packets),
        )
        .word(counters.received_multicasts)
        .word(0)
        .word(counters.sent_bytes)
        .word(counters.sent_packets)
        .word(0)
        .word(0)
        .word(counters.send_errors)
        .word(counters.send_drops)
        .word(counters.received_bytes)
        .word(0)
        .word(0)
        .word(counters.sent_bytes)
        .word(0)
        .word(0)
        .half(COMPARTMENT)
        .half(0);
    let fixed =
        hardware_address(identity(link), link, permanent(link)).half(link.is_physical.into());
    Row {
        key: luid(link).to_le_bytes().to_vec(),
        settable: settable.into_bytes(),
        changing: changing.into_bytes(),
        fixed: media(fixed, link).into_bytes(),
    }
}

fn listed_interface(link: &Link) -> Row {
    const OPERATION_AT: usize = 0x218;
    const PERMANENT_AT: usize = 0x248;
    const ADMINISTRATION_AT: usize = 0x268;
    const SPEED_AT: usize = 0x270;
    const CONNECTION_AT: usize = 0x284;
    const END: usize = 0x290;
    const FLAGS_AT: usize = 0x22c;
    let changing = counted(
        Fields::default().half(COMPARTMENT).bytes(&COMPARTMENT_GUID),
        alias(link),
    )
    .until(OPERATION_AT)
    .half(operation(link))
    .half(0)
    .half(link.mtu);
    let mut address = permanent(link).to_vec();
    address.resize(32, 0);
    let changing = hardware_address(changing, link, &link.address)
        .until(PERMANENT_AT)
        .bytes(&address)
        .until(ADMINISTRATION_AT)
        .half(administration(link))
        .until(SPEED_AT)
        .word(speed(link))
        .word(speed(link))
        .until(CONNECTION_AT)
        .half(connection(link))
        .until(END);
    let fixed = identity(link).until(FLAGS_AT).half(link.is_physical.into());
    Row {
        key: luid(link).to_le_bytes().to_vec(),
        settable: Vec::new(),
        changing: changing.into_bytes(),
        fixed: media(fixed, link).into_bytes(),
    }
}

fn translation(key: &[u8], value: &[u8]) -> Row {
    Row {
        key: key.to_vec(),
        settable: value.to_vec(),
        changing: value.to_vec(),
        fixed: value.to_vec(),
    }
}

fn interface_rows(table: u64) -> Result<Vec<Row>, NtStatus> {
    const COMPARTMENT_LEN: usize = 0x668;
    const GUID_AT: usize = 0x654;
    let links = links()?;
    Ok(match table {
        0 => links.iter().map(interface).collect(),
        1 => links.iter().map(listed_interface).collect(),
        2 => links
            .iter()
            .map(|link| translation(&link.index.to_le_bytes(), &luid(link).to_le_bytes()))
            .collect(),
        5 | 0x10 => vec![translation(&[], &COMPARTMENT.to_le_bytes())],
        6 => {
            let name = counted(Fields::default(), "Network").into_bytes();
            vec![translation(&COMPARTMENT_GUID, &name)]
        }
        7 => {
            let compartment = Fields::default()
                .until(GUID_AT)
                .bytes(&COMPARTMENT_GUID)
                .until(COMPARTMENT_LEN)
                .into_bytes();
            vec![translation(&COMPARTMENT.to_le_bytes(), &compartment)]
        }
        8 => {
            let current = Fields::default().half(COMPARTMENT).half(0).into_bytes();
            vec![translation(&[], &current)]
        }
        0xb => vec![translation(&COMPARTMENT_GUID, &COMPARTMENT.to_le_bytes())],
        0xe | 0xf => Vec::new(),
        table => return Err(unknown(Module::Interfaces, table)),
    })
}

fn unknown(module: Module, table: u64) -> NtStatus {
    tracing::debug!(?module, table, "unknown network table");
    NtStatus::NOT_FOUND
}

fn links() -> Result<Vec<Link>, NtStatus> {
    links::links().map_err(|error| failed(&error))
}

pub(super) fn failed(error: &std::io::Error) -> NtStatus {
    tracing::warn!("failed to read network configuration: {error}");
    NtStatus::UNSUCCESSFUL
}

fn internet_interface(link: &Link, module: Module) -> Row {
    const METRIC_AT: usize = 0x1c;
    const REACHABLE_TIME: u32 = 30_000;
    const RETRANSMIT_TIME: u32 = 1000;
    const PATH_MTU_TIMEOUT: u32 = 600_000;
    const DETECTION_COUNT: u32 = 3;
    const LINK_LOCAL_ALWAYS_ON: u32 = 1;
    const LINK_LOCAL_TIMEOUT: u32 = 6500;
    const ROUTER_DISCOVERY_BY_DHCP: u32 = 2;
    const SETTABLE_LEN: usize = 0xf0;
    const CHANGING_LEN: usize = 0x58;
    const FIXED_LEN: usize = 0x20;
    let is_loopback = is_loopback(link);
    let metric = if is_loopback {
        LOOPBACK_METRIC
    } else {
        INTERFACE_METRIC
    };
    let mut settable = Fields::default()
        .bytes(&[0, 0, 0, 0, 0, 1, 1, 0])
        .until(0x14)
        .half(ROUTER_DISCOVERY_BY_DHCP)
        .until(METRIC_AT)
        .half(metric)
        .half(REACHABLE_TIME)
        .half(RETRANSMIT_TIME)
        .half(PATH_MTU_TIMEOUT)
        .half(if is_loopback { 0 } else { DETECTION_COUNT })
        .half(LINK_LOCAL_ALWAYS_ON)
        .half(LINK_LOCAL_TIMEOUT);
    for level in 0..16 {
        settable = settable.half(match level {
            0 | 0xe => 1,
            _ => link.index,
        });
    }
    let prefix = if module == Module::Internet6 { 64 } else { 0 };
    let settable = settable.half(link.mtu).half(prefix).until(SETTABLE_LEN);
    let changing = Fields::default()
        .half(link.index)
        .half(COMPARTMENT)
        .half(0)
        .half(REACHABLE_TIME)
        .half(is_up(link).into())
        .until(CHANGING_LEN);
    Row {
        key: luid(link).to_le_bytes().to_vec(),
        settable: settable.into_bytes(),
        changing: changing.into_bytes(),
        fixed: vec![0; FIXED_LEN],
    }
}

fn address_key(link: &Link, address: &[u8]) -> Vec<u8> {
    let key = Fields::default().word(luid(link)).bytes(address);
    let len = if address.len() == 4 { 0x10 } else { 0x18 };
    key.until(len).into_bytes()
}

fn local_address(link: &Link, local: &Local) -> Row {
    const MANUAL: u32 = 1;
    const WELL_KNOWN: u32 = 2;
    const BY_ROUTER: u32 = 4;
    const FROM_LINK: u32 = 4;
    const PREFERRED: u32 = 4;
    const TENTATIVE: u32 = 1;
    let is_version4 = local.address.len() == 4;
    let is_static = local.flags & libc::IFA_F_PERMANENT != 0;
    let is_link_local = local.address.starts_with(&[0xfe, 0x80]);
    let (prefix_origin, suffix_origin) = match (is_version4, is_static) {
        _ if is_loopback(link) => (WELL_KNOWN, WELL_KNOWN),
        (false, _) if is_link_local => (WELL_KNOWN, FROM_LINK),
        (true, _) | (_, true) => (MANUAL, MANUAL),
        (false, false) => (BY_ROUTER, FROM_LINK),
    };
    let scope = if is_link_local { link.index } else { 0 };
    let state = if local.flags & libc::IFA_F_TENTATIVE == 0 {
        PREFERRED
    } else {
        TENTATIVE
    };
    Row {
        key: address_key(link, &local.address),
        settable: Fields::default()
            .half(local.preferred)
            .half(local.valid)
            .half(prefix_origin)
            .half(suffix_origin)
            .half(local.prefix.into())
            .half(0)
            .half(0)
            .into_bytes(),
        changing: Fields::default().half(scope).half(state).into_bytes(),
        fixed: vec![0; 8],
    }
}

pub(super) fn neighbour_row(link: &Link, neighbour: &Neighbour) -> Row {
    const ADDRESS_ROOM: usize = 32;
    let state = match neighbour.state {
        libc::NUD_INCOMPLETE => 1,
        libc::NUD_PROBE => 2,
        libc::NUD_DELAY => 3,
        libc::NUD_STALE => 4,
        libc::NUD_REACHABLE => 5,
        libc::NUD_PERMANENT | libc::NUD_NOARP => 6,
        _ => 0,
    };
    let key = Fields::default()
        .word(luid(link))
        .word(luid(link))
        .bytes(&neighbour.address);
    let key_len = if neighbour.address.len() == 4 {
        0x18
    } else {
        0x20
    };
    let mut settable = neighbour.hardware.clone();
    settable.resize(ADDRESS_ROOM, 0);
    Row {
        key: key.until(key_len).into_bytes(),
        settable,
        changing: Fields::default()
            .half(state)
            .half(0)
            .byte(neighbour.is_router.into())
            .byte(u8::from(state == 0))
            .short(neighbour.hardware.len() as u16)
            .half(COMPARTMENT)
            .into_bytes(),
        fixed: vec![0; 4],
    }
}

fn origin(route: &Route) -> (u32, u32) {
    const LOCAL: u32 = 2;
    const MANAGED: u32 = 3;
    const WELL_KNOWN: u32 = 1;
    const BY_ROUTER: u32 = 3;
    const MADE_BY_ROUTER: u8 = 9;
    match route.origin {
        libc::RTPROT_KERNEL => (LOCAL, WELL_KNOWN),
        MADE_BY_ROUTER => (MANAGED, BY_ROUTER),
        _ => (MANAGED, 0),
    }
}

fn route_key(link: &Link, route: &Route) -> Fields {
    let is_version4 = route.to.len() == 4;
    let zero = [0; 16];
    let gateway = route.gateway.as_deref().unwrap_or(&zero[..route.to.len()]);
    Fields::default()
        .half(0)
        .bytes(&route.to)
        .byte(route.prefix)
        .until(if is_version4 { 0x18 } else { 0x28 })
        .word(luid(link))
        .word(luid(link))
        .bytes(gateway)
        .until(if is_version4 { 0x30 } else { 0x48 })
}

fn route_settings(fields: Fields, route: &Route) -> Fields {
    let (protocol, _) = origin(route);
    let is_loopback = route.to.first() == Some(&127);
    fields
        .half(0)
        .half(FOR_EVER)
        .half(FOR_EVER)
        .half(route.metric)
        .half(protocol)
        .byte(is_loopback.into())
        .byte(1)
        .byte(0)
        .byte(1)
        .half(0)
}

fn route_row(link: &Link, route: &Route) -> Row {
    let (_, source) = origin(route);
    Row {
        key: route_key(link, route).into_bytes(),
        settable: route_settings(Fields::default(), route)
            .half(0)
            .into_bytes(),
        changing: Fields::default()
            .half(0)
            .half(0)
            .half(0)
            .half(0)
            .bytes(&route.to)
            .into_bytes(),
        fixed: Fields::default().half(source).half(link.index).into_bytes(),
    }
}

fn with_link<T>(
    links: &[Link],
    items: &[T],
    index: impl Fn(&T) -> u32,
    row: impl Fn(&Link, &T) -> Row,
) -> Vec<Row> {
    items
        .iter()
        .filter_map(|item| {
            let link = links.iter().find(|link| link.index == index(item))?;
            Some(row(link, item))
        })
        .collect()
}

fn internet_rows(module: Module, table: u64) -> Result<Vec<Row>, NtStatus> {
    const DEFAULT_LIFE: u32 = 128;
    const NOT_FORWARDING: u32 = 2;
    let family = module.family();
    let links = links()?;
    let read = |error: std::io::Error| failed(&error);
    Ok(match table {
        2 => {
            let locals = links::locals(family).map_err(read)?;
            let routes = links::routes(family).map_err(read)?;
            let mut row = translation(&COMPARTMENT.to_le_bytes(), &[]);
            row.settable = Fields::default()
                .half(NOT_FORWARDING)
                .half(0)
                .half(DEFAULT_LIFE)
                .until(0x30)
                .into_bytes();
            row.changing = Fields::default()
                .half(links.len() as u32)
                .half(routes.len() as u32)
                .half(0)
                .half(locals.len() as u32)
                .into_bytes();
            vec![row]
        }
        3 => vec![control_statistics(module)],
        6 => vec![statistics(module)],
        INTERNET_INTERFACES => links
            .iter()
            .map(|link| internet_interface(link, module))
            .collect(),
        10 => with_link(
            &links,
            &links::locals(family).map_err(read)?,
            |local| local.index,
            local_address,
        ),
        11 => with_link(
            &links,
            &links::neighbours(family).map_err(read)?,
            |neighbour| neighbour.index,
            neighbour_row,
        ),
        16 => with_link(
            &links,
            &links::routes(family).map_err(read)?,
            |route| route.index,
            route_row,
        ),
        8 | 9 | 12 | 13 => Vec::new(),
        table => return Err(unknown(module, table)),
    })
}

pub(super) struct Counts(Vec<(String, u64)>);

impl Counts {
    pub(super) fn of(protocol: &str) -> Self {
        let text = fs::read_to_string("/proc/net/snmp").unwrap_or_default();
        let mut lines = text
            .lines()
            .filter_map(|line| line.split_once(": "))
            .filter(|(name, _)| *name == protocol)
            .map(|(_, rest)| rest.split_whitespace());
        let (Some(names), Some(values)) = (lines.next(), lines.next()) else {
            return Self(Vec::new());
        };
        Self(
            names
                .map(str::to_owned)
                .zip(values.map(|value| value.parse::<i64>().unwrap_or_default() as u64))
                .collect(),
        )
    }

    fn of_version6(protocol: &str) -> Self {
        let text = fs::read_to_string("/proc/net/snmp6").unwrap_or_default();
        Self(
            text.lines()
                .filter_map(|line| {
                    let mut words = line.split_whitespace();
                    let name = words.next()?.strip_prefix(protocol)?;
                    Some((name.to_owned(), words.next()?.parse().ok()?))
                })
                .collect(),
        )
    }

    pub(super) fn get(&self, name: &str) -> u64 {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map_or(0, |(_, value)| *value)
    }
}

fn statistics(module: Module) -> Row {
    const LEN: usize = 0xd0;
    let is_version6 = module == Module::Internet6;
    let counts = if is_version6 {
        Counts::of_version6("Ip6")
    } else {
        Counts::of("Ip")
    };
    let half = |name: &str| counts.get(name) as u32;
    let received = counts.get("InReceives");
    let requests = counts.get("OutRequests");
    let changing = Fields::default()
        .until(0x10)
        .word(received)
        .word(counts.get("InOctets"))
        .word(counts.get("ForwDatagrams"))
        .word(counts.get("InDelivers"))
        .word(requests)
        .word(0)
        .word(0)
        .word(counts.get("OutOctets"))
        .until(0x80)
        .word(counts.get("InHdrErrors"))
        .half(half("InAddrErrors"))
        .half(half("InUnknownProtos"))
        .half(0)
        .half(half("ReasmReqds"))
        .half(half("ReasmOKs"))
        .half(half("ReasmFails"))
        .half(half("InDiscards"))
        .half(half("OutNoRoutes"))
        .half(half("OutDiscards"))
        .half(0)
        .half(half("FragOKs"))
        .half(half("FragFails"))
        .half(half("FragCreates"))
        .until(LEN);
    Row {
        key: Vec::new(),
        settable: Vec::new(),
        changing: changing.into_bytes(),
        fixed: (counts.get("ReasmTimeout") as u32).to_le_bytes().to_vec(),
    }
}

fn control_statistics(module: Module) -> Row {
    const TYPES: usize = 256;
    const NAMED: [(usize, &str); 6] = [
        (0, "EchoReps"),
        (3, "DestUnreachs"),
        (5, "Redirects"),
        (8, "Echos"),
        (11, "TimeExcds"),
        (12, "ParmProbs"),
    ];
    let is_version6 = module == Module::Internet6;
    let counts = if is_version6 {
        Counts::of_version6("Icmp6")
    } else {
        Counts::of("Icmp")
    };
    let mut fields = Fields::default();
    for direction in ["In", "Out"] {
        let mut types = [0; TYPES];
        if is_version6 {
            for (kind, count) in types.iter_mut().enumerate() {
                *count = counts.get(&format!("{direction}Type{kind}")) as u32;
            }
        } else {
            for (kind, name) in NAMED {
                types[kind] = counts.get(&format!("{direction}{name}")) as u32;
            }
        }
        fields = fields
            .half(counts.get(&format!("{direction}Msgs")) as u32)
            .half(counts.get(&format!("{direction}Errors")) as u32);
        for count in types {
            fields = fields.half(count);
        }
    }
    Row {
        changing: fields.into_bytes(),
        ..Row::default()
    }
}

pub(super) fn rows(module: Module, table: u64) -> Result<Vec<Row>, NtStatus> {
    let mut rows = match module {
        Module::Interfaces => interface_rows(table)?,
        Module::Internet4 | Module::Internet6 => internet_rows(module, table)?,
        Module::Tcp => sockets::tcp_rows(table).ok_or_else(|| unknown(module, table))?,
        Module::Udp => sockets::udp_rows(table).ok_or_else(|| unknown(module, table))?,
    };
    let network = &Session::current().network;
    network.settings.apply(module, table, &mut rows);
    if module == Module::Interfaces {
        rows.sort_by_key(|row| {
            row.key
                .first_chunk()
                .map_or(0, |key| u64::from_le_bytes(*key))
        });
    }
    Ok(rows)
}

pub(super) fn best_route(module: Module, key: &[u8]) -> Result<Row, NtStatus> {
    const ADDRESS_AT: usize = 4;
    let len = if module == Module::Internet4 { 4 } else { 16 };
    let luid_at = if len == 4 { 0x18 } else { 0x30 };
    let to = key
        .get(ADDRESS_AT..ADDRESS_AT + len)
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let wanted = key
        .get(luid_at..luid_at + 8)
        .and_then(|luid| luid.try_into().ok())
        .map_or(0, u64::from_le_bytes);
    let links = links()?;
    let family = module.family();
    let routes = links::routes(family).map_err(|error| failed(&error))?;
    let matches = |route: &Route| {
        let bits = usize::from(route.prefix);
        let whole = bits / 8;
        let rest = 0xffu8.checked_shl(8 - (bits % 8) as u32).unwrap_or(0);
        route.to[..whole] == to[..whole]
            && (bits % 8 == 0 || (route.to[whole] ^ to[whole]) & rest == 0)
    };
    let (link, route) = routes
        .iter()
        .filter(|route| matches(route))
        .filter_map(|route| {
            let link = links.iter().find(|link| link.index == route.index)?;
            (is_up(link) && (wanted == 0 || luid(link) == wanted)).then_some((link, route))
        })
        .min_by_key(|(_, route)| (std::cmp::Reverse(route.prefix), route.metric))
        .ok_or(NtStatus::NETWORK_UNREACHABLE)?;
    let source = match source_for(to, link) {
        Some(IpAddr::V4(address)) => address.octets().to_vec(),
        Some(IpAddr::V6(address)) => address.octets().to_vec(),
        None => vec![0; len],
    };
    let (_, origin) = origin(route);
    let answer = route_settings(route_key(link, route), route)
        .half(0)
        .half(0)
        .half(origin)
        .half(link.index)
        .half(0)
        .bytes(&source)
        .until(if len == 4 { 0x68 } else { 0x98 });
    Ok(Row {
        changing: answer.into_bytes(),
        ..Row::default()
    })
}

fn source_for(to: &[u8], through: &Link) -> Option<IpAddr> {
    const ANY_PORT: u16 = 9;
    let to = match to.len() {
        4 => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(to).ok()?)),
        _ => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(to).ok()?)),
    };
    let any: IpAddr = if to.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let family = if to.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let socket = std::net::UdpSocket::bind((any, 0)).ok()?;
    links::send_through(socket.as_raw_fd(), family, through.index).ok()?;
    socket.connect((to, ANY_PORT)).ok()?;
    socket.local_addr().ok().map(|address| address.ip())
}
