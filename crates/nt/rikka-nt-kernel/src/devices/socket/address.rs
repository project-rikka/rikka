use std::net::{IpAddr, Ipv6Addr};

use rikka_nt_abi::NtStatus;

use crate::bytes::array;

const WINDOWS_INET6: u16 = 23;
const UNIX_PATH_AT: usize = 2;
pub(super) const LEN_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug)]
pub(super) struct Address {
    bytes: [u8; LEN_LIMIT],
    len: usize,
}

pub(super) fn family_from(windows: i32) -> Result<i32, NtStatus> {
    match windows as u16 {
        1 => Ok(libc::AF_UNIX),
        2 => Ok(libc::AF_INET),
        WINDOWS_INET6 => Ok(libc::AF_INET6),
        _ => Err(NtStatus::NOT_SUPPORTED),
    }
}

impl Address {
    pub(super) fn from_windows(bytes: &[u8]) -> Result<Self, NtStatus> {
        let family = bytes.first_chunk().ok_or(NtStatus::INVALID_PARAMETER)?;
        let family = family_from(u16::from_le_bytes(*family).into())?;
        let needed = match family {
            libc::AF_INET => size_of::<libc::sockaddr_in>(),
            libc::AF_INET6 => size_of::<libc::sockaddr_in6>(),
            _ => {
                let path = &bytes[UNIX_PATH_AT..];
                UNIX_PATH_AT
                    + path
                        .iter()
                        .position(|byte| *byte == 0)
                        .unwrap_or(path.len())
                    + 1
            }
        };
        let mut address = Self {
            bytes: [0; LEN_LIMIT],
            len: needed.min(LEN_LIMIT),
        };
        let given = bytes.len().min(address.len);
        address.bytes[..given].copy_from_slice(&bytes[..given]);
        address.bytes[..2].copy_from_slice(&(family as u16).to_le_bytes());
        Ok(address)
    }

    pub(super) fn filled(
        fill: impl FnOnce(*mut libc::sockaddr, *mut libc::socklen_t) -> i32,
    ) -> Result<(Self, i32), std::io::Error> {
        let mut address = Self {
            bytes: [0; LEN_LIMIT],
            len: 0,
        };
        let mut len = LEN_LIMIT as libc::socklen_t;
        let made = fill(address.bytes.as_mut_ptr().cast(), &raw mut len);
        if made < 0 {
            return Err(std::io::Error::last_os_error());
        }
        address.len = (len as usize).min(LEN_LIMIT);
        Ok((address, made))
    }

    pub(super) fn from_linux(bytes: &[u8]) -> Self {
        let mut address = Self {
            bytes: [0; LEN_LIMIT],
            len: bytes.len().min(LEN_LIMIT),
        };
        address.bytes[..address.len].copy_from_slice(&bytes[..address.len]);
        address
    }

    pub(super) fn unix(path: &[u8]) -> Result<Self, NtStatus> {
        let len = UNIX_PATH_AT + path.len() + 1;
        if len > size_of::<libc::sockaddr_un>() {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let mut address = Self {
            bytes: [0; LEN_LIMIT],
            len,
        };
        address.bytes[..UNIX_PATH_AT].copy_from_slice(&(libc::AF_UNIX as u16).to_le_bytes());
        address.bytes[UNIX_PATH_AT..len - 1].copy_from_slice(path);
        Ok(address)
    }

    pub(super) fn autobound() -> Self {
        let mut address = Self {
            bytes: [0; LEN_LIMIT],
            len: UNIX_PATH_AT,
        };
        address.bytes[..UNIX_PATH_AT].copy_from_slice(&(libc::AF_UNIX as u16).to_le_bytes());
        address
    }

    pub(super) fn unix_path(&self) -> Option<&[u8]> {
        if self.family() != libc::AF_UNIX {
            return None;
        }
        let path = self.bytes.get(UNIX_PATH_AT..self.len)?;
        path.split(|byte| *byte == 0).next()
    }

    pub(super) fn without_host_name(self) -> Self {
        if self.family() != libc::AF_UNIX {
            return self;
        }
        let mut unnamed = Self::autobound();
        unnamed.len += 1;
        unnamed
    }

    pub(super) fn pointer(&self) -> *const libc::sockaddr {
        self.bytes.as_ptr().cast()
    }

    pub(super) fn len(&self) -> libc::socklen_t {
        self.len as libc::socklen_t
    }

    pub(super) fn family(&self) -> i32 {
        u16::from_le_bytes([self.bytes[0], self.bytes[1]]).into()
    }

    pub(super) fn with_port(mut self, port: u16) -> Self {
        self.bytes[2..4].copy_from_slice(&port.to_be_bytes());
        self
    }

    pub(super) fn of_internet(&self) -> Option<(IpAddr, u16)> {
        let address = match self.family() {
            libc::AF_INET => IpAddr::from(array::<4>(&self.bytes, 4)?),
            libc::AF_INET6 => Ipv6Addr::from(array::<16>(&self.bytes, 8)?).to_canonical(),
            _ => return None,
        };
        Some((address, u16::from_be_bytes(array(&self.bytes, 2)?)))
    }

    pub(super) fn to_windows(self) -> Vec<u8> {
        let mut bytes = self.bytes[..self.len].to_vec();
        if bytes.len() >= 2 && self.family() == libc::AF_INET6 {
            bytes[..2].copy_from_slice(&WINDOWS_INET6.to_le_bytes());
        }
        bytes
    }

    pub(super) fn is_unspecified(&self) -> bool {
        match self.family() {
            libc::AF_INET => self.bytes[4..8] == [0; 4],
            libc::AF_INET6 => self.bytes[8..24] == [0; 16],
            _ => false,
        }
    }
}
