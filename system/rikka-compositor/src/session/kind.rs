use rikka_bus::Bus;
use rikka_private_bus::PrivateBus;
use rikka_settings::Layers;

#[derive(Debug)]
pub(crate) enum SessionKind {
    Login,
    Nested(PrivateBus),
    Headless(Option<SessionBus>),
}

#[derive(Debug)]
pub(crate) enum SessionBus {
    Private(PrivateBus),
    Joined(String),
}

impl SessionKind {
    pub(crate) fn bus(&self) -> Option<Bus> {
        match (self.is_login(), self.bus_address()) {
            (true, _) => Some(Bus::Session),
            (false, Some(address)) => Some(Bus::Address(address.to_owned())),
            (false, None) => None,
        }
    }

    pub(crate) fn is_login(&self) -> bool {
        matches!(self, SessionKind::Login)
    }

    pub(crate) fn bus_address(&self) -> Option<&str> {
        match self {
            SessionKind::Nested(bus) | SessionKind::Headless(Some(SessionBus::Private(bus))) => {
                Some(bus.address())
            }
            SessionKind::Headless(Some(SessionBus::Joined(address))) => Some(address),
            SessionKind::Login | SessionKind::Headless(None) => None,
        }
    }

    pub(crate) fn settings_layers(&self) -> rikka_settings::Result<Layers> {
        let layers = Layers::resolve()?;
        Ok(match self {
            SessionKind::Nested(_) => layers.volatile(),
            SessionKind::Login | SessionKind::Headless(_) => layers,
        })
    }
}
