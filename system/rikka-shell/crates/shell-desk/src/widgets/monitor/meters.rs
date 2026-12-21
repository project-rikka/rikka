use desk_layout::Meter;
use rikka_format::{format_bytes, percent};
use rikka_sysmon::Vitals;
use rikka_ui::{Label, MaterialSymbol, tr};
use shell_feeds::symbols;
use shell_feeds::vitals::{RECEIVE, SEND, Trace, brief_rate, celsius, rate, used_of};

pub(super) struct MeterReading {
    pub(crate) meter: Meter,
    pub(crate) level: Option<f32>,
    pub(crate) shown: Label,
    brief: Option<Label>,
    pub(crate) detail: Option<Label>,
    pub(crate) aside: Option<Label>,
}

impl MeterReading {
    #[must_use]
    pub(crate) fn label(&self) -> Label {
        named(self.meter)
    }

    #[must_use]
    pub(crate) fn symbol(&self) -> MaterialSymbol {
        match self.meter {
            Meter::Cpu => symbols::PROCESSOR,
            Meter::Memory => symbols::MEMORY,
            Meter::Gpu => symbols::GRAPHICS,
            Meter::Network => symbols::TRAFFIC,
            Meter::Disk => symbols::STORAGE,
        }
    }

    #[must_use]
    pub(super) fn brief(&self) -> Label {
        self.brief.clone().unwrap_or_else(|| self.shown.clone())
    }

    #[must_use]
    pub(crate) fn trace(&self) -> Trace {
        match self.meter {
            Meter::Cpu => Trace::Cpu,
            Meter::Memory => Trace::Memory,
            Meter::Gpu => Trace::Gpu,
            Meter::Network => Trace::Receive,
            Meter::Disk => Trace::Io,
        }
    }
}

#[must_use]
pub(crate) fn gauged(meter: Meter, vitals: &Vitals) -> Option<MeterReading> {
    let gauged = |level: Option<f32>, shown: String, detail: Option<Label>| MeterReading {
        meter,
        level,
        shown: Label::from(shown),
        brief: None,
        detail,
        aside: None,
    };
    Some(match meter {
        Meter::Cpu => {
            let temperature = vitals.cpu_temperature().map(celsius);
            let details: Vec<String> = [
                (vitals.cpu.ghz > 0.0).then(|| format!("{:.1} GHz", vitals.cpu.ghz)),
                temperature.clone(),
            ]
            .into_iter()
            .flatten()
            .collect();
            MeterReading {
                aside: temperature.map(Label::from),
                ..gauged(
                    Some(vitals.cpu.usage),
                    percent(vitals.cpu.usage),
                    (!details.is_empty()).then(|| Label::from(details.join(" · "))),
                )
            }
        }
        Meter::Memory => {
            let memory = &vitals.memory;
            let reading = gauged(
                Some(memory.fraction()),
                format_bytes(memory.used),
                Some(used_of(memory.used, memory.total)),
            );
            MeterReading {
                brief: Some(Label::from(percent(memory.fraction()))),
                aside: Some(reading.shown.clone()),
                ..reading
            }
        }
        Meter::Gpu => {
            let gpu = vitals.main_gpu()?;
            let temperature = gpu.temperature.map(celsius);
            let mut details = vec![gpu.name.clone()];
            details.extend(temperature.clone());
            MeterReading {
                aside: temperature.map(Label::from),
                ..gauged(
                    Some(gpu.usage),
                    percent(gpu.usage),
                    Some(Label::from(details.join(" · "))),
                )
            }
        }
        Meter::Network => {
            let traffic = vitals.traffic();
            MeterReading {
                brief: Some(Label::from(format!(
                    "{RECEIVE}{}",
                    brief_rate(traffic.receive)
                ))),
                aside: Some(Label::from(format!("{SEND}{}", brief_rate(traffic.send)))),
                ..gauged(
                    None,
                    format!("{RECEIVE} {}/s", brief_rate(traffic.receive)),
                    Some(Label::from(format!("{SEND} {}", rate(traffic.send)))),
                )
            }
        }
        Meter::Disk => {
            let volume = vitals.system_volume()?;
            let free = format_bytes(volume.available);
            let io = vitals.io();
            let detail = tr!(
                "shell.desk.widget.monitor.free",
                free = free.as_str(),
                read = rate(io.read).as_str(),
                write = rate(io.write).as_str(),
            );
            MeterReading {
                aside: Some(Label::from(free)),
                ..gauged(
                    Some(volume.fraction()),
                    percent(volume.fraction()),
                    Some(detail),
                )
            }
        }
    })
}

#[must_use]
pub(crate) fn named(meter: Meter) -> Label {
    match meter {
        Meter::Cpu => tr!("shell.desk.widget.monitor.cpu"),
        Meter::Memory => tr!("shell.desk.widget.monitor.memory"),
        Meter::Gpu => tr!("shell.desk.widget.monitor.gpu"),
        Meter::Network => tr!("shell.desk.widget.monitor.network"),
        Meter::Disk => tr!("shell.desk.widget.monitor.disk"),
    }
}
