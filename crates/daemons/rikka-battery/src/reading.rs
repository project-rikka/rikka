use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Charge {
    #[default]
    Unknown,
    Charging,
    Discharging,
    Empty,
    Full,
}

impl Charge {
    pub(crate) fn from_code(code: u32) -> Charge {
        match code {
            1 | 5 => Charge::Charging,
            2 | 6 => Charge::Discharging,
            3 => Charge::Empty,
            4 => Charge::Full,
            _ => Charge::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Warning {
    #[default]
    None,
    Low,
    Critical,
    Action,
}

impl Warning {
    pub(crate) fn from_code(code: u32) -> Warning {
        match code {
            3 => Warning::Low,
            4 => Warning::Critical,
            5 => Warning::Action,
            _ => Warning::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub charge: f32,
    pub state: Charge,
    pub left: Option<Duration>,
    pub warning: Warning,
    pub rate: Option<f32>,
}

/// How a battery reading is drawn, independent of any icon set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    /// Taking charge from a supply.
    Charging,
    /// Fully charged.
    Full,
    /// So low that the person should be warned.
    Alert,
    /// Lit bars out of [`Gauge::BARS`], from empty to full.
    Bars(u8),
}

impl Gauge {
    /// Bars of a full gauge.
    pub const BARS: u8 = 6;

    const ALERT_BELOW: f32 = 0.1;
}

impl Reading {
    /// Classifies the reading for drawing.
    #[must_use]
    pub fn gauge(&self) -> Gauge {
        match self.state {
            Charge::Charging => Gauge::Charging,
            Charge::Full => Gauge::Full,
            _ if self.charge <= Gauge::ALERT_BELOW => Gauge::Alert,
            _ => Gauge::Bars(
                ((self.charge.clamp(0.0, 1.0) * f32::from(Gauge::BARS)).round() as u8)
                    .min(Gauge::BARS),
            ),
        }
    }
}
