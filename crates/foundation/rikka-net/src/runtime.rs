use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Handle, Runtime};

const WORKER_THREADS: usize = 2;

pub(crate) fn shared() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();

    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKER_THREADS)
            .thread_name("rikka-net")
            .on_thread_park(rikka_heap::release_thread_memory)
            .enable_all()
            .build()
            .expect("failed to start rikka-net runtime")
    })
}

pub(crate) fn handle() -> Handle {
    Handle::try_current().unwrap_or_else(|_| shared().handle().clone())
}

pub(crate) fn block_on<F>(future: F) -> F::Output
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    shared().spawn(async move {
        let _ = sender.send(future.await);
    });

    receiver.recv().expect("rikka-net task panicked")
}

pub(crate) fn block_on_local<F: Future>(future: F) -> F::Output {
    shared().block_on(future)
}

/// A lazily started Tokio runtime with two worker threads, owned by one service client.
#[derive(Debug)]
pub struct ServiceRuntime {
    name: &'static str,
    runtime: OnceLock<Runtime>,
}

impl ServiceRuntime {
    /// Names the worker threads `name`; the runtime starts on first use.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            runtime: OnceLock::new(),
        }
    }

    pub fn handle(&self) -> Handle {
        self.runtime
            .get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(WORKER_THREADS)
                    .thread_name(self.name)
                    .on_thread_park(rikka_heap::release_thread_memory)
                    .enable_all()
                    .build()
                    .unwrap_or_else(|error| {
                        panic!("failed to start {} runtime: {error}", self.name)
                    })
            })
            .handle()
            .clone()
    }

    /// Runs `work` on this runtime, answering `cancelled` when its task is dropped or panics.
    pub async fn run<T, E, F>(&self, work: F, cancelled: E) -> Result<T, E>
    where
        F: Future<Output = Result<T, E>> + Send + 'static,
        T: Send + 'static,
        E: Send + 'static,
    {
        self.handle().spawn(work).await.map_err(|_| cancelled)?
    }
}
