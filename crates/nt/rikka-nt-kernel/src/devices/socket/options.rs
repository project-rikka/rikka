use std::os::fd::RawFd;
use std::time::Duration;

use rikka_nt_abi::NtStatus;

use super::failed;

const WINDOWS_SOCKET: u32 = 0xffff;

#[derive(Clone, Copy, Debug)]
enum Value {
    Number,
    Milliseconds,
    Linger,
    Bytes,
    Nothing,
}

fn known(level: u32, name: u32) -> Option<(i32, i32, Value)> {
    use Value::{Bytes, Linger, Milliseconds, Nothing, Number};
    let socket = |name: i32, value: Value| Some((libc::SOL_SOCKET, name, value));
    match (level, name) {
        (WINDOWS_SOCKET, 0x0004) => socket(libc::SO_REUSEADDR, Number),
        (WINDOWS_SOCKET, 0x0008) => socket(libc::SO_KEEPALIVE, Number),
        (WINDOWS_SOCKET, 0x0010) => socket(libc::SO_DONTROUTE, Number),
        (WINDOWS_SOCKET, 0x0020) => socket(libc::SO_BROADCAST, Number),
        (WINDOWS_SOCKET, 0x0080) => socket(libc::SO_LINGER, Linger),
        (WINDOWS_SOCKET, 0x0100) => socket(libc::SO_OOBINLINE, Number),
        (WINDOWS_SOCKET, 0x1001) => socket(libc::SO_SNDBUF, Number),
        (WINDOWS_SOCKET, 0x1002) => socket(libc::SO_RCVBUF, Number),
        (WINDOWS_SOCKET, 0x1005) => socket(libc::SO_SNDTIMEO, Milliseconds),
        (WINDOWS_SOCKET, 0x1006) => socket(libc::SO_RCVTIMEO, Milliseconds),
        (WINDOWS_SOCKET, 0x1007) => socket(libc::SO_ERROR, Number),
        (WINDOWS_SOCKET, 0x1008) => socket(libc::SO_TYPE, Number),
        (WINDOWS_SOCKET, _) => socket(0, Nothing),
        (0, 1) => Some((libc::IPPROTO_IP, libc::IP_OPTIONS, Bytes)),
        (0, 2) => Some((libc::IPPROTO_IP, libc::IP_HDRINCL, Number)),
        (0, 3) => Some((libc::IPPROTO_IP, libc::IP_TOS, Number)),
        (0, 4) => Some((libc::IPPROTO_IP, libc::IP_TTL, Number)),
        (0, 9) => Some((libc::IPPROTO_IP, libc::IP_MULTICAST_IF, Bytes)),
        (0, 10) => Some((libc::IPPROTO_IP, libc::IP_MULTICAST_TTL, Number)),
        (0, 11) => Some((libc::IPPROTO_IP, libc::IP_MULTICAST_LOOP, Number)),
        (0, 12) => Some((libc::IPPROTO_IP, libc::IP_ADD_MEMBERSHIP, Bytes)),
        (0, 13) => Some((libc::IPPROTO_IP, libc::IP_DROP_MEMBERSHIP, Bytes)),
        (0, 14) => Some((libc::IPPROTO_IP, libc::IP_MTU_DISCOVER, Number)),
        (0, 19) => Some((libc::IPPROTO_IP, libc::IP_PKTINFO, Number)),
        (0, 31) => Some((libc::IPPROTO_IP, libc::IP_UNICAST_IF, Bytes)),
        (0, _) => Some((0, 0, Nothing)),
        (41, 4) => Some((libc::IPPROTO_IPV6, libc::IPV6_UNICAST_HOPS, Number)),
        (41, 9) => Some((libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_IF, Number)),
        (41, 10) => Some((libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_HOPS, Number)),
        (41, 11) => Some((libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_LOOP, Number)),
        (41, 12) => Some((libc::IPPROTO_IPV6, libc::IPV6_ADD_MEMBERSHIP, Bytes)),
        (41, 13) => Some((libc::IPPROTO_IPV6, libc::IPV6_DROP_MEMBERSHIP, Bytes)),
        (41, 19) => Some((libc::IPPROTO_IPV6, libc::IPV6_RECVPKTINFO, Number)),
        (41, 27) => Some((libc::IPPROTO_IPV6, libc::IPV6_V6ONLY, Number)),
        (41, _) => Some((0, 0, Nothing)),
        (6, 1) => Some((libc::IPPROTO_TCP, libc::TCP_NODELAY, Number)),
        (6, 3) => Some((libc::IPPROTO_TCP, libc::TCP_KEEPIDLE, Number)),
        (6, 4) => Some((libc::IPPROTO_TCP, libc::TCP_MAXSEG, Number)),
        (6, 16) => Some((libc::IPPROTO_TCP, libc::TCP_KEEPCNT, Number)),
        (6, 17) => Some((libc::IPPROTO_TCP, libc::TCP_KEEPINTVL, Number)),
        (6, _) => Some((0, 0, Nothing)),
        (17, 2) => Some((libc::IPPROTO_UDP, libc::UDP_SEGMENT, Number)),
        (17, 3) => Some((libc::IPPROTO_UDP, libc::UDP_GRO, Number)),
        (17, _) => Some((0, 0, Nothing)),
        _ => None,
    }
}

fn number(bytes: &[u8]) -> i32 {
    let mut value = [0; 4];
    let len = bytes.len().min(4);
    value[..len].copy_from_slice(&bytes[..len]);
    i32::from_le_bytes(value)
}

fn set_raw<T>(socket: RawFd, level: i32, name: i32, value: &T, len: usize) -> Result<(), NtStatus> {
    let at = std::ptr::from_ref(value).cast();
    let set = unsafe { libc::setsockopt(socket, level, name, at, len as libc::socklen_t) };
    if set == 0 { Ok(()) } else { Err(failed()) }
}

pub(super) fn limit_unanswered(socket: RawFd, limit: Option<Duration>) -> Result<(), NtStatus> {
    let limit = limit.map_or(0, |limit| limit.as_millis() as u32);
    let name = libc::TCP_USER_TIMEOUT;
    set_raw(socket, libc::IPPROTO_TCP, name, &limit, size_of::<u32>())
}

pub(super) fn sending_link(socket: RawFd) -> Result<u32, NtStatus> {
    let mut link = 0u32;
    let mut len = size_of::<u32>() as libc::socklen_t;
    let got = unsafe {
        libc::getsockopt(
            socket,
            libc::IPPROTO_IP,
            libc::IP_UNICAST_IF,
            (&raw mut link).cast(),
            &raw mut len,
        )
    };
    if got == 0 {
        Ok(u32::from_be(link))
    } else {
        Err(failed())
    }
}

pub(super) fn send_through(socket: RawFd, link: u32) -> Result<(), NtStatus> {
    crate::devices::network::send_through(socket, libc::AF_INET, link).map_err(|_| failed())
}

pub(super) fn keep_to_version_6(socket: RawFd) -> Result<(), NtStatus> {
    let name = libc::IPV6_V6ONLY;
    set_raw(socket, libc::IPPROTO_IPV6, name, &1_i32, size_of::<i32>())
}

pub(super) fn set(socket: RawFd, level: u32, name: u32, bytes: &[u8]) -> Result<(), NtStatus> {
    const DOES_NOT_FRAGMENT: (u32, u32) = (0, 14);
    let Some((host_level, host_name, value)) = known(level, name) else {
        return Err(NtStatus::NOT_SUPPORTED);
    };
    match value {
        Value::Nothing => Ok(()),
        Value::Number => {
            let mut value = number(bytes);
            if (level, name) == DOES_NOT_FRAGMENT {
                value = if value == 0 {
                    libc::IP_PMTUDISC_DONT
                } else {
                    libc::IP_PMTUDISC_DO
                };
            }
            set_raw(socket, host_level, host_name, &value, 4)
        }
        Value::Milliseconds => {
            let value = i64::from(number(bytes));
            let time = libc::timeval {
                tv_sec: value / 1000,
                tv_usec: value % 1000 * 1000,
            };
            let len = size_of::<libc::timeval>();
            set_raw(socket, host_level, host_name, &time, len)
        }
        Value::Linger => {
            let pair = bytes
                .first_chunk::<4>()
                .ok_or(NtStatus::INVALID_PARAMETER)?;
            let linger = libc::linger {
                l_onoff: u16::from_le_bytes([pair[0], pair[1]]).into(),
                l_linger: u16::from_le_bytes([pair[2], pair[3]]).into(),
            };
            let len = size_of::<libc::linger>();
            set_raw(socket, host_level, host_name, &linger, len)
        }
        Value::Bytes => {
            let at = bytes.as_ptr().cast();
            let len = bytes.len() as libc::socklen_t;
            let set = unsafe { libc::setsockopt(socket, host_level, host_name, at, len) };
            if set == 0 { Ok(()) } else { Err(failed()) }
        }
    }
}

pub(super) fn get(
    socket: RawFd,
    level: u32,
    name: u32,
    capacity: usize,
) -> Result<Vec<u8>, NtStatus> {
    let Some((host_level, host_name, value)) = known(level, name) else {
        return Err(NtStatus::NOT_SUPPORTED);
    };
    let mut bytes = vec![0u8; capacity.clamp(size_of::<libc::timeval>(), 256)];
    if !matches!(value, Value::Nothing) {
        let mut len = bytes.len() as libc::socklen_t;
        let at = bytes.as_mut_ptr().cast();
        let got = unsafe { libc::getsockopt(socket, host_level, host_name, at, &raw mut len) };
        if got != 0 {
            return Err(failed());
        }
    }
    let half = |at: usize| number(&bytes[at..]);
    let answer = match value {
        Value::Number | Value::Nothing => half(0).to_le_bytes().to_vec(),
        Value::Milliseconds => (half(0) * 1000 + half(8) / 1000).to_le_bytes().to_vec(),
        Value::Linger => {
            let mut pair = (half(0) as u16).to_le_bytes().to_vec();
            pair.extend((half(4) as u16).to_le_bytes());
            pair
        }
        Value::Bytes => bytes,
    };
    Ok(answer[..answer.len().min(capacity)].to_vec())
}
