use std::net::IpAddr;

use remote_access::{Lobby, Seat};

fn address(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn one_source_cannot_fill_the_lobby() {
    let lobby = Lobby::default();
    let mut seats: Vec<Seat> = (0..4)
        .map(|_| lobby.enter(address("192.168.1.9")).unwrap())
        .collect();
    assert!(lobby.enter(address("192.168.1.9")).is_none());
    assert!(lobby.enter(address("::ffff:192.168.1.9")).is_none());
    assert!(lobby.enter(address("192.168.1.10")).is_some());

    seats.pop();
    assert!(lobby.enter(address("192.168.1.9")).is_some());
}

#[test]
fn addresses_of_one_ipv6_network_count_as_one_source() {
    let lobby = Lobby::default();
    let _seats: Vec<Seat> = (1..=4)
        .map(|host| lobby.enter(address(&format!("fd00::{host}"))).unwrap())
        .collect();
    assert!(lobby.enter(address("fd00::ffff:1")).is_none());
    assert!(lobby.enter(address("fd00:0:0:1::1")).is_some());
}

#[test]
fn lobby_is_bounded_across_sources_and_empties() {
    let lobby = Lobby::default();
    let seats: Vec<Seat> = (0..32)
        .map(|host| lobby.enter(address(&format!("10.0.0.{host}"))).unwrap())
        .collect();
    assert!(lobby.is_crowded());
    assert!(lobby.enter(address("10.0.1.1")).is_none());
    drop(seats);
    assert!(!lobby.is_crowded());
    assert!(lobby.enter(address("10.0.1.1")).is_some());
}
