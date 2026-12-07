use std::collections::VecDeque;

use zbus::blocking::Connection;
use zbus::proxy::CacheProperties;

use rikka_bus::{Daemon, Fault, Rule, Signals, Watch};

use crate::error::Result;
use crate::state::Keyboard;

const SERVICE: &str = "org.freedesktop.UPower";
const PATH: &str = "/org/freedesktop/UPower/KbdBacklight";
const INTERFACE: &str = "org.freedesktop.UPower.KbdBacklight";
const CHANGED: &str = "BrightnessChangedWithSource";

#[zbus::proxy(
    interface = "org.freedesktop.UPower.KbdBacklight",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower/KbdBacklight",
    gen_async = false
)]
trait KbdBacklight {
    fn get_max_brightness(&self) -> zbus::Result<i32>;

    fn get_brightness(&self) -> zbus::Result<i32>;

    fn set_brightness(&self, value: i32) -> zbus::Result<()>;
}

#[derive(Debug)]
pub(crate) struct KeyboardLight {
    proxy: KbdBacklightProxy<'static>,
    shown: Keyboard,
    unechoed: VecDeque<u32>,
}

impl KeyboardLight {
    pub(crate) fn found(connection: &Connection) -> Option<KeyboardLight> {
        let proxy = KbdBacklightProxy::builder(connection)
            .cache_properties(CacheProperties::No)
            .build()
            .ok()?;
        let maximum = proxy
            .get_max_brightness()
            .inspect_err(|error| tracing::debug!(%error, "no keyboard backlight"))
            .ok()
            .and_then(|maximum| u32::try_from(maximum).ok())
            .filter(|maximum| *maximum > 0)?;
        let level = proxy
            .get_brightness()
            .ok()
            .and_then(|level| u32::try_from(level).ok())
            .unwrap_or_default();
        let lit = match level {
            0 => maximum,
            level => level,
        };
        Some(KeyboardLight {
            proxy,
            shown: Keyboard {
                level,
                maximum,
                lit,
            },
            unechoed: VecDeque::new(),
        })
    }

    pub(crate) fn shown(&self) -> Keyboard {
        self.shown
    }

    pub(crate) fn set(&mut self, level: u32) -> Result<()> {
        let level = level.min(self.shown.maximum);
        self.proxy
            .set_brightness(i32::try_from(level).unwrap_or(i32::MAX))
            .map_err(|error| Fault::from_zbus(Daemon::UPower, &error))?;
        self.unechoed.push_back(level);
        self.shown = self.shown.at(level);
        Ok(())
    }

    pub(crate) fn heard(&mut self, level: i32) -> Option<Keyboard> {
        let level = u32::try_from(level).ok()?;
        if let Some(echoed) = self.unechoed.iter().position(|written| *written == level) {
            self.unechoed.drain(..=echoed);
            return None;
        }
        self.unechoed.clear();
        if level == self.shown.level {
            return None;
        }
        self.shown = self.shown.at(level);
        Some(self.shown)
    }
}

pub(crate) fn watch(
    connection: &Connection,
    deliver: impl Fn(i32) -> bool + Send + 'static,
) -> zbus::Result<Watch> {
    Signals::new()
        .rule(
            Rule::new()
                .sender(SERVICE)
                .path(PATH)
                .interface(INTERFACE)
                .member(CHANGED),
        )
        .each(
            connection,
            |message| {
                let (level, _source): (i32, String) = message.body().deserialize().ok()?;
                Some(level)
            },
            deliver,
        )
}
