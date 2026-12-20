use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use rikka_seam::net::SocketListener;
use rikka_seam::{Call, EventInfo, Manifest, Method, MethodInfo, Publisher, Service};
use rikka_session::agents::{
    self, Agent, AgentId, BOARD, Board, CAPABILITY, CHANGED, Doing, Happening, MOMENT, Moment,
    Sighting, VERSION,
};
use rikka_test_seam::Host;

const PATIENCE: Duration = Duration::from_secs(10);

struct Agents(Board);

impl Service for Agents {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .method(MethodInfo::new(BOARD))
            .event(EventInfo::new(CHANGED).latest())
            .event(EventInfo::new(MOMENT))
    }

    fn call(&mut self, (): &mut (), method: Method, call: Call) {
        match &*method {
            BOARD => call.encode(&self.0),
            _ => call.unknown_method(),
        }
    }
}

struct Served {
    publisher: Publisher,
    _listener: SocketListener,
    _host: Host,
}

fn serve(path: &Path, board: Board) -> Served {
    let (published, publisher) = mpsc::channel();
    let host = Host::start(move |seam| {
        let context = seam
            .register(Agents(board))
            .expect("agents should register");
        published
            .send(context.publisher().clone())
            .expect("test should wait for the publisher");
    });
    let listener =
        SocketListener::serve(path, host.client().clone()).expect("agents socket should bind");
    Served {
        publisher: publisher.recv().expect("host should publish"),
        _listener: listener,
        _host: host,
    }
}

fn next(sightings: &mut BoxStream<'static, Sighting>) -> Sighting {
    rikka_worker::block_on_timeout(sightings.next(), PATIENCE)
        .expect("a sighting should arrive in time")
        .expect("sightings should not end")
}

fn agent(thread: &str, doing: Doing) -> Agent {
    Agent {
        id: AgentId {
            project: PathBuf::from("/work/rikka"),
            thread: thread.to_owned(),
        },
        project: "rikka".to_owned(),
        title: format!("thread {thread}"),
        doing,
    }
}

#[test]
fn sightings_follow_a_host_that_comes_and_goes() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let path = folder.path().join(format!("{}.sock", agents::SOCKET));
    let mut sightings = agents::sightings_at(path.clone());

    let working = Board {
        agents: vec![agent("a", Doing::Working)],
    };
    let served = serve(&path, working.clone());
    assert_eq!(next(&mut sightings), Sighting::Board(working.clone()));

    let asking = Board {
        agents: vec![agent("a", Doing::Asking)],
    };
    served
        .publisher
        .emit(CHANGED, &asking)
        .expect("board should publish");
    assert_eq!(next(&mut sightings), Sighting::Board(asking));

    let moment = Moment {
        agent: agent("a", Doing::Asking).id,
        project: "rikka".to_owned(),
        title: "thread a".to_owned(),
        happening: Happening::Finished,
    };
    served
        .publisher
        .emit(MOMENT, &moment)
        .expect("moment should publish");
    assert_eq!(next(&mut sightings), Sighting::Moment(moment));

    drop(served);
    assert_eq!(next(&mut sightings), Sighting::Board(Board::default()));

    let _again = serve(&path, working.clone());
    assert_eq!(next(&mut sightings), Sighting::Board(working));
}
