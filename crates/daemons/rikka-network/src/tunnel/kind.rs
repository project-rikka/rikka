use crate::tunnel::openvpn::OpenVpnTunnel;
use crate::tunnel::protun::ProtunTunnel;
use crate::tunnel::wireguard::WireGuardTunnel;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tunnel {
    WireGuard(WireGuardTunnel),
    OpenVpn(OpenVpnTunnel),
    Protun(ProtunTunnel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TunnelKind {
    WireGuard,
    OpenVpn,
    Protun,
}

impl Tunnel {
    #[must_use]
    pub fn kind(&self) -> TunnelKind {
        match self {
            Tunnel::WireGuard(_) => TunnelKind::WireGuard,
            Tunnel::OpenVpn(_) => TunnelKind::OpenVpn,
            Tunnel::Protun(_) => TunnelKind::Protun,
        }
    }
}

impl From<WireGuardTunnel> for Tunnel {
    fn from(tunnel: WireGuardTunnel) -> Tunnel {
        Tunnel::WireGuard(tunnel)
    }
}

impl From<OpenVpnTunnel> for Tunnel {
    fn from(tunnel: OpenVpnTunnel) -> Tunnel {
        Tunnel::OpenVpn(tunnel)
    }
}

impl From<ProtunTunnel> for Tunnel {
    fn from(tunnel: ProtunTunnel) -> Tunnel {
        Tunnel::Protun(tunnel)
    }
}
