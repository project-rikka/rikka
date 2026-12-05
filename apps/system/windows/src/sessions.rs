use std::collections::{BTreeMap, HashMap, HashSet};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Arc;

use jiff::Timestamp;
use rikka_app::prelude::*;
use rikka_sync::Mutex;
use windows_launch::{Ended, Exit, Session, SessionId, Skipped, Started};
use windows_library::{App, AppId};
use windows_prefix::PrefixId;

use crate::manager::Manager;
use crate::services::failed;
use crate::tools::{duplicate_pidfd, wait_exit};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Activity {
    Idle,
    Starting,
    Running,
    Stopping,
}

struct Running {
    session: Arc<Mutex<Session>>,
    app: Option<AppId>,
    prefix: PrefixId,
    log: PathBuf,
    stopping: bool,
}

#[derive(Default)]
pub(crate) struct Sessions {
    running: BTreeMap<SessionId, Running>,
    starting: HashSet<AppId>,
    pub(crate) failures: HashMap<AppId, String>,
    pub(crate) skipped: HashMap<AppId, Vec<Skipped>>,
    last_logs: HashMap<AppId, PathBuf>,
}

impl std::fmt::Debug for Sessions {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Sessions")
            .field("running", &self.running.len())
            .field("starting", &self.starting.len())
            .finish()
    }
}

impl Sessions {
    pub(crate) fn activity(&self, app: &AppId) -> Activity {
        if self.starting.contains(app) {
            return Activity::Starting;
        }
        let mut found = self
            .running
            .values()
            .filter(|running| running.app.as_ref() == Some(app));
        match found.next() {
            None => Activity::Idle,
            Some(first) if first.stopping && found.all(|running| running.stopping) => {
                Activity::Stopping
            }
            Some(_) => Activity::Running,
        }
    }

    pub(crate) fn is_prefix_running(&self, prefix: &PrefixId) -> bool {
        self.running
            .values()
            .any(|running| &running.prefix == prefix)
    }

    pub(crate) fn running_apps(&self) -> usize {
        self.running
            .values()
            .filter_map(|running| running.app.as_ref())
            .collect::<HashSet<_>>()
            .len()
    }

    pub(crate) fn log_of(&self, app: &AppId) -> Option<PathBuf> {
        self.running
            .values()
            .rev()
            .find(|running| running.app.as_ref() == Some(app))
            .map(|running| running.log.clone())
            .or_else(|| self.last_logs.get(app).cloned())
    }
}

impl Manager {
    pub(crate) fn attach_sessions(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.supervisor.sessions().map_err(failed),
            |manager: &mut Manager, attached: Result<Vec<Session>, String>| match attached {
                Ok(sessions) => {
                    for session in sessions {
                        manager.track(session);
                    }
                }
                Err(error) => manager.notice = Some(error),
            },
        );
    }

    pub(crate) fn play(&mut self, id: AppId) {
        if self.sessions.activity(&id) != Activity::Idle {
            return;
        }
        let (Some(services), Some(app)) = (self.services(), self.app(&id).cloned()) else {
            self.notice = Some(tr!("windows.error.unknown-app", id = id.as_str()).to_string());
            return;
        };
        self.sessions.failures.remove(&id);
        self.sessions.skipped.remove(&id);
        self.sessions.starting.insert(id.clone());
        let preferences = self.preferences.clone();
        spawn_blocking(
            move || services.launch(&app, &preferences),
            move |manager: &mut Manager, started: Result<Started, String>| {
                manager.sessions.starting.remove(&id);
                match started {
                    Ok(started) => {
                        if !started.skipped.is_empty() {
                            manager.sessions.skipped.insert(id.clone(), started.skipped);
                        }
                        manager.track(started.session);
                        manager.follow_log();
                    }
                    Err(error) => {
                        manager.sessions.failures.insert(id.clone(), error);
                    }
                }
            },
        );
    }

    pub(crate) fn stop(&mut self, id: &AppId) {
        let sessions: Vec<(SessionId, Arc<Mutex<Session>>)> = self
            .sessions
            .running
            .iter_mut()
            .filter(|(_, running)| running.app.as_ref() == Some(id) && !running.stopping)
            .map(|(key, running)| {
                running.stopping = true;
                (key.clone(), Arc::clone(&running.session))
            })
            .collect();
        for (key, session) in sessions {
            let app = id.clone();
            spawn_blocking(
                move || session.lock().stop().map_err(failed),
                move |manager: &mut Manager, stopped: Result<(), String>| {
                    if let Some(running) = manager.sessions.running.get_mut(&key) {
                        running.stopping = false;
                    }
                    if let Err(error) = stopped {
                        manager.sessions.failures.insert(app.clone(), error);
                    }
                },
            );
        }
    }

    fn track(&mut self, session: Session) {
        let key = session.id().clone();
        let app = AppId::new(session.label().as_str()).ok();
        let pidfd = duplicate_pidfd(&session);
        self.sessions.running.insert(
            key.clone(),
            Running {
                app,
                prefix: session.prefix().clone(),
                log: session.log_path().to_owned(),
                session: Arc::new(Mutex::new(session)),
                stopping: false,
            },
        );
        match pidfd {
            Ok(Some(pidfd)) => wait_for(key, pidfd),
            Ok(None) => self.session_exited(key),
            Err(error) => self.notice = Some(error),
        }
    }

    fn session_exited(&mut self, key: SessionId) {
        let Some(running) = self.sessions.running.get(&key) else {
            return;
        };
        let session = Arc::clone(&running.session);
        spawn_blocking(
            move || session.lock().try_wait().map_err(failed),
            move |manager: &mut Manager, ended: Result<Option<Ended>, String>| match ended {
                Ok(Some(ended)) => manager.finish(&key, ended),
                Ok(None) => {}
                Err(error) => {
                    manager.sessions.running.remove(&key);
                    manager.notice = Some(error);
                }
            },
        );
    }

    fn finish(&mut self, key: &SessionId, ended: Ended) {
        let Some(running) = self.sessions.running.remove(key) else {
            return;
        };
        self.prefix_stopped(&running.prefix);
        let Some(app) = running.app else {
            return;
        };
        self.sessions.last_logs.insert(app.clone(), running.log);
        match ended.exit {
            Exit::Code(0) => {}
            Exit::Code(code) => {
                self.sessions.failures.insert(
                    app.clone(),
                    tr!("windows.run.exited", code = &code.to_string()).to_string(),
                );
            }
            Exit::Signal(signal) if running.stopping => {
                tracing::debug!(signal, "stopped program ended");
            }
            Exit::Signal(signal) => {
                self.sessions.failures.insert(
                    app.clone(),
                    tr!("windows.error.signal", signal = &signal.to_string()).to_string(),
                );
            }
            Exit::Unknown => {}
        }
        let Some(services) = self.services() else {
            return;
        };
        if self.app(&app).is_none() {
            return;
        }
        let played = ended.play_time;
        spawn_blocking(
            move || {
                services
                    .library
                    .finish_session(&app, Timestamp::now(), played)
                    .map_err(failed)
            },
            |manager: &mut Manager, saved: Result<App, String>| match saved {
                Ok(app) => manager.replace_app(app),
                Err(error) => manager.notice = Some(error),
            },
        );
    }
}

fn wait_for(key: SessionId, pidfd: OwnedFd) {
    spawn_blocking(
        move || wait_exit(&pidfd).map_err(failed),
        move |manager: &mut Manager, waited: Result<(), String>| match waited {
            Ok(()) => manager.session_exited(key.clone()),
            Err(error) => manager.notice = Some(error),
        },
    );
}
