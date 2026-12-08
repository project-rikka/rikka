use desk_layout::Meter;
use rikka_format::format_bytes;
use rikka_sysmon::Vitals;
use rikka_ui::{Label, tr};
use shell_feeds::percent;
use shell_feeds::vitals::{RECEIVE, SEND, Trace, brief_rate, celsius, rate, used_of};

pub(super) struct MeterReading {
    pub(crate) meter: Meter,
    pub(crate) level: Option<f32>,
    pub(crate) shown: Label,
    brief: Option<Label>,
    pub(crate) detail: Option<Label>,
}

impl MeterReading {
    #[must_use]
    pub(crate) fn label(&self) -> Label {
        named(self.meter)
    }

    #[must_use]
    pub(crate) fn short(&self) -> Label {
        short(self.meter)
    }

    #[must_use]
    pub(super) fn brief(&self) -> Label {
        self.brief.clone().unwrap_or_else(|| self.shown.clone())
    }

    #[must_use]
    pub(super) fn headline(&self) -> Label {
        match self.meter {
            Meter::Network => self.brief(),
            Meter::Cpu | Meter::Memory | Meter::Gpu | Meter::Disk => self.shown.clone(),
        }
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
    };
    Some(match meter {
        Meter::Cpu => {
            let details: Vec<String> = [
                (vitals.cpu.ghz > 0.0).then(|| format!("{:.1} GHz", vitals.cpu.ghz)),
                vitals.cpu_temperature().map(celsius),
            ]
            .into_iter()
            .flatten()
            .collect();
            gauged(
                Some(vitals.cpu.usage),
                percent(vitals.cpu.usage),
                (!details.is_empty()).then(|| Label::from(details.join(" · "))),
            )
        }
        Meter::Memory => {
            let memory = &vitals.memory;
            MeterReading {
                brief: Some(Label::from(percent(memory.fraction()))),
                ..gauged(
                    Some(memory.fraction()),
                    format_bytes(memory.used),
                    Some(used_of(memory.used, memory.total)),
                )
            }
        }
        Meter::Gpu => {
            let gpu = vitals.main_gpu()?;
            let mut details = vec![gpu.name.clone()];
            details.extend(gpu.temperature.map(celsius));
            gauged(
                Some(gpu.usage),
                percent(gpu.usage),
                Some(Label::from(details.join(" · "))),
            )
        }
        Meter::Network => {
            let traffic = vitals.traffic();
            MeterReading {
                brief: Some(Label::from(format!(
                    "{RECEIVE}{}",
                    brief_rate(traffic.receive)
                ))),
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
            gauged(
                Some(volume.fraction()),
                percent(volume.fraction()),
                Some(detail),
            )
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

fn short(meter: Meter) -> Label {
    match meter {
        Meter::Cpu => tr!("shell.desk.widget.monitor.short.cpu"),
        Meter::Memory => tr!("shell.desk.widget.monitor.short.memory"),
        Meter::Gpu => tr!("shell.desk.widget.monitor.short.gpu"),
        Meter::Network => tr!("shell.desk.widget.monitor.short.network"),
        Meter::Disk => tr!("shell.desk.widget.monitor.short.disk"),
    }
}
