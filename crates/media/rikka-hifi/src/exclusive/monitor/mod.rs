mod feed;
mod stream;

use rikka_hifi_core::Monitor;
use rikka_pipewire::{Connection, LoopWorker};

use crate::device::Device;
use crate::identity::Identity;
use feed::Intake;
use stream::{Publishing, Setup};

pub(crate) use feed::Feed;

pub(crate) const NAME: &str = "rikka-hifi-monitor";

const QUEUED_SECONDS: usize = 1;

#[derive(Debug, thiserror::Error)]
#[error("failed to publish the exclusive output's monitor: {0}")]
pub(crate) struct Unpublished(#[from] rikka_worker::Error<pipewire::Error>);

pub(crate) struct MonitorNode {
    activity: pipewire::channel::Sender<bool>,
    _worker: LoopWorker,
}

impl MonitorNode {
    pub(crate) fn publish(
        identity: &Identity,
        device: &Device,
        monitor: Monitor,
    ) -> Result<(MonitorNode, Feed), Unpublished> {
        let (feed, intake) = feed::open(
            monitor.unit_bytes(),
            monitor.output_rate() as usize * QUEUED_SECONDS,
        );
        let setup = Setup {
            identity: identity.clone(),
            node: format!(
                "{}.{}-{}.monitor",
                identity.id, device.id.card, device.id.device
            ),
            description: format!("Monitor of {}", device.name),
            monitor,
        };
        let (activity, arriving) = pipewire::channel::channel();
        let worker = rikka_pipewire::spawn(NAME, move |stopping| {
            run(&setup, intake, stopping, arriving)
        })?;
        Ok((
            MonitorNode {
                activity,
                _worker: worker,
            },
            feed,
        ))
    }

    pub(crate) fn set_active(&self, active: bool) {
        if self.activity.send(active).is_err() {
            tracing::debug!("monitor loop already stopped");
        }
    }
}

impl std::fmt::Debug for MonitorNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MonitorNode").finish_non_exhaustive()
    }
}

fn run(
    setup: &Setup,
    intake: Intake,
    stopping: pipewire::channel::Receiver<()>,
    activity: pipewire::channel::Receiver<bool>,
) -> Result<impl FnOnce() + use<>, pipewire::Error> {
    let connection = Connection::open()?;
    let publishing = Publishing::connect(connection.core(), setup, intake)?;
    Ok(move || {
        connection.serve(stopping, activity, move |active| {
            publishing.set_active(active);
        });
    })
}
