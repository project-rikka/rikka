use std::collections::BTreeMap;

use rikka_app::prelude::*;
use rikka_seam::net::SocketListener;
use rikka_seam::{
    Call, Dispatcher, EventInfo, Manifest, Method, MethodInfo, Publisher, Seam, SeamError, Service,
};
use rikka_session::agents::{
    self, Agent, AgentId, Board, CAPABILITY, CHANGED, Happening, MOMENT, Moment, OPEN, Opening,
    VERSION,
};

use crate::agents::{Agents, Doing};
use crate::labels;
use crate::workbench::{ProjectId, Workbench};

pub(crate) struct Presence {
    seam: Seam<Asked>,
    publisher: Publisher,
    board: Board,
    _listener: SocketListener,
}

#[derive(Default)]
struct Asked {
    board: Board,
    openings: Vec<(Opening, Call)>,
}

struct Calls(Sender<Shared<Workbench>>);

impl Dispatcher for Calls {
    fn enqueue(&self, call: Call) {
        let sent = self
            .0
            .send(move |shared: &mut Shared<Workbench>| serve(shared, call));
        if sent.is_err() {
            tracing::debug!("ADE closed before an agents call arrived");
        }
    }
}

struct AgentsService;

impl Service<Asked> for AgentsService {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .summary("ADE's agents: which threads work or wait, and opening one")
            .method(MethodInfo::new(agents::BOARD).summary("Every thread an agent works on now"))
            .method(MethodInfo::new(OPEN).summary("Bring a thread forward in ADE"))
            .event(
                EventInfo::new(CHANGED)
                    .summary("The working threads changed")
                    .latest(),
            )
            .event(EventInfo::new(MOMENT).summary("A thread started asking, finished or failed"))
    }

    fn call(&mut self, asked: &mut Asked, method: Method, call: Call) {
        match &*method {
            agents::BOARD => call.encode(&asked.board),
            OPEN => match call.decode::<Opening>() {
                Ok(opening) => asked.openings.push((opening, call)),
                Err(error) => call.fail(SeamError::invalid_params(error)),
            },
            _ => call.unknown_method(),
        }
    }
}

impl Presence {
    pub(crate) fn start(sender: Sender<Shared<Workbench>>) -> Option<Presence> {
        let path = agents::socket_path()?;
        let mut seam = Seam::new(Calls(sender));
        let context = seam
            .register(AgentsService)
            .inspect_err(|error| tracing::warn!("cannot register rikka.agents: {error}"))
            .ok()?;
        let listener = SocketListener::serve(&path, seam.client())
            .inspect_err(|error| tracing::warn!("cannot serve {}: {error}", path.display()))
            .ok()?;
        Some(Presence {
            publisher: context.publisher().clone(),
            seam,
            board: Board::default(),
            _listener: listener,
        })
    }

    pub(crate) fn serve(&mut self, call: Call) -> Vec<(Opening, Call)> {
        let mut asked = Asked {
            board: self.board.clone(),
            openings: Vec::new(),
        };
        self.seam.dispatch(&mut asked, call);
        asked.openings
    }

    pub(crate) fn publish(&mut self, board: Board) {
        if board == self.board {
            return;
        }
        if let Err(error) = self.publisher.emit(CHANGED, &board) {
            tracing::debug!("cannot publish the agents board: {error}");
        }
        self.board = board;
    }

    pub(crate) fn tell(&self, moment: &Moment) {
        if let Err(error) = self.publisher.emit(MOMENT, moment) {
            tracing::debug!("cannot publish an agents moment: {error}");
        }
    }
}

impl std::fmt::Debug for Presence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Presence")
            .field("agents", &self.board.agents.len())
            .finish_non_exhaustive()
    }
}

fn serve(shared: &mut Shared<Workbench>, call: Call) {
    let openings = shared.get_mut().roster_mut().serve(call);
    for (opening, call) in openings {
        crate::frame::open_agent(
            shared,
            opening.agent.project,
            opening.agent.thread,
            opening.token,
        );
        call.done();
    }
}

pub(crate) fn board(agents: &BTreeMap<ProjectId, Agents>) -> Board {
    Board {
        agents: agents
            .values()
            .flat_map(|project| {
                let name = labels::file_name(&project.root);
                project.busy.iter().map(move |busy| Agent {
                    id: AgentId {
                        project: project.root.clone(),
                        thread: busy.thread.clone(),
                    },
                    project: name.clone(),
                    title: busy.title.clone(),
                    doing: match busy.doing {
                        Doing::Working => agents::Doing::Working,
                        Doing::Asking => agents::Doing::Asking,
                    },
                })
            })
            .collect(),
    }
}

pub(crate) fn moments(before: &Agents, after: &Agents) -> Vec<Moment> {
    let name = labels::file_name(&after.root);
    let moment = |thread: &str, title: &str, happening| Moment {
        agent: AgentId {
            project: after.root.clone(),
            thread: thread.to_owned(),
        },
        project: name.clone(),
        title: title.to_owned(),
        happening,
    };
    let asked = after
        .busy
        .iter()
        .filter(|busy| busy.doing == Doing::Asking)
        .filter(|busy| {
            before
                .busy(&busy.thread)
                .is_none_or(|was| was.doing != Doing::Asking)
        })
        .map(|busy| moment(&busy.thread, &busy.title, Happening::Asking));
    let ended = before
        .busy
        .iter()
        .filter(|was| after.busy(&was.thread).is_none())
        .map(|was| {
            let happening = match after.failed.as_deref() == Some(was.thread.as_str()) {
                true => Happening::Failed,
                false => Happening::Finished,
            };
            moment(&was.thread, &was.title, happening)
        });
    asked.chain(ended).collect()
}
