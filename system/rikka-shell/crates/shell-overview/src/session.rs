use futures_util::{Stream, StreamExt};
use rikka_seam::SeamClient;
use rikka_session::toplevels::{self, State as Windows};
use rikka_session::workspaces::{self, State as Spaces};
use rikka_worker::Observable;
use shell_kit::detached_future;

const FOLLOWING: &str = "rikka-overview-session";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) workspaces: Spaces,
    pub(crate) windows: Windows,
}

#[derive(Clone, Debug)]
pub(crate) struct Session(Observable<Known>);

#[derive(Clone, Debug, Default, PartialEq)]
struct Known {
    workspaces: Option<Spaces>,
    windows: Option<Windows>,
}

enum Change {
    Workspaces(Spaces),
    Windows(Windows),
}

impl Session {
    #[must_use]
    pub(crate) fn follow(seam: &SeamClient) -> Session {
        let known = Observable::<Known>::default();
        let changes = futures_util::stream::select(
            workspaces::states(seam).map(Change::Workspaces),
            toplevels::states(seam).map(Change::Windows),
        );
        detached_future(FOLLOWING, {
            let known = known.clone();
            changes.for_each(move |change| {
                known.modify(|known| match change {
                    Change::Workspaces(spaces) => replaced(&mut known.workspaces, spaces),
                    Change::Windows(windows) => replaced(&mut known.windows, windows),
                });
                std::future::ready(())
            })
        });
        Session(known)
    }

    #[must_use]
    pub(crate) fn snapshot(&self) -> Option<Snapshot> {
        self.0.with(Known::snapshot)
    }

    pub(crate) fn snapshots(&self) -> impl Stream<Item = Snapshot> + Send + 'static + use<> {
        let changes = self.0.changes();
        let current = self.0.get();
        futures_util::stream::once(std::future::ready(current))
            .chain(changes)
            .filter_map(|known| std::future::ready(known.snapshot()))
    }
}

impl Known {
    fn snapshot(&self) -> Option<Snapshot> {
        Some(Snapshot {
            workspaces: self.workspaces.clone()?,
            windows: self.windows.clone()?,
        })
    }
}

fn replaced<T: PartialEq>(slot: &mut Option<T>, value: T) -> bool {
    let changed = slot.as_ref() != Some(&value);
    *slot = Some(value);
    changed
}
