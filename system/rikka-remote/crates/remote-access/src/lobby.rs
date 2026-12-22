use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;

use rikka_sync::Mutex;

const SEATS_PER_SOURCE: usize = 4;
const SEATS: usize = 32;
const CROWDED: usize = 8;

const SOURCE_PREFIX_V6: u128 = u128::MAX << 64;

/// Counts the connections that have not signed in yet, so strangers cannot pile them up.
#[derive(Clone, Debug, Default)]
pub struct Lobby(Arc<Mutex<HashMap<IpAddr, usize>>>);

/// One unauthenticated connection's place in the [`Lobby`], given back when dropped.
#[derive(Debug)]
pub struct Seat {
    lobby: Lobby,
    source: IpAddr,
}

impl Lobby {
    /// Whether enough connections wait that new ones should first prove their address.
    #[must_use]
    pub fn is_crowded(&self) -> bool {
        self.0.lock().values().sum::<usize>() >= CROWDED
    }

    /// Takes a place for a connection from `address`, unless its source or the lobby is full.
    #[must_use]
    pub fn enter(&self, address: IpAddr) -> Option<Seat> {
        let source = source_of(address);
        let mut taken = self.0.lock();
        let waiting = taken.values().sum::<usize>();
        let from_source = taken.get(&source).copied().unwrap_or_default();
        if waiting >= SEATS || from_source >= SEATS_PER_SOURCE {
            return None;
        }
        taken.insert(source, from_source + 1);
        Some(Seat {
            lobby: self.clone(),
            source,
        })
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut taken = self.lobby.0.lock();
        if let Some(count) = taken.get_mut(&self.source) {
            *count -= 1;
            if *count == 0 {
                taken.remove(&self.source);
            }
        }
    }
}

fn source_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from(u128::from(address) & SOURCE_PREFIX_V6)),
        address => address,
    }
}
