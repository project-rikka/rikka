use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

type Work<T> = Box<dyn FnOnce() -> T + Send>;

pub struct Ahead<T> {
    state: State<T>,
}

enum State<T> {
    Running {
        result: Receiver<T>,
        thread: JoinHandle<()>,
    },
    Inline(Work<T>),
}

impl<T: Send + 'static> Ahead<T> {
    pub fn start(name: &'static str, work: impl FnOnce() -> T + Send + 'static) -> Ahead<T> {
        let work: Work<T> = Box::new(work);
        let (handing, handed) = mpsc::sync_channel::<Work<T>>(1);
        let (finished, result) = mpsc::sync_channel(1);
        let started = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let work = handed.recv().expect("the work is handed over at start");
                let _ = finished.send(work());
            });
        let state = match started {
            Ok(thread) => {
                handing.send(work).expect("the thread waits for its work");
                State::Running { result, thread }
            }
            Err(error) => {
                tracing::warn!("failed to start {name}, running it when needed: {error}");
                State::Inline(work)
            }
        };
        Ahead { state }
    }

    pub fn join(self) -> T {
        match self.state {
            State::Running { result, thread } => match result.recv() {
                Ok(value) => value,
                Err(_) => match thread.join() {
                    Err(panic) => std::panic::resume_unwind(panic),
                    Ok(()) => unreachable!("the thread sends its result before it ends"),
                },
            },
            State::Inline(work) => work(),
        }
    }
}

impl<T> std::fmt::Debug for Ahead<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = match self.state {
            State::Running { .. } => "running",
            State::Inline(_) => "inline",
        };
        f.debug_struct("Ahead").field("state", &state).finish()
    }
}
