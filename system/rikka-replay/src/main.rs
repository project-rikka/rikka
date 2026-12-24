mod clock;
mod controller;
mod engine;
mod error;
mod folder;
mod options;
mod saving;
mod service;
mod sound;
mod store;

use std::process::ExitCode;
use std::sync::mpsc;

use rikka_seam::net::{SocketClient, SocketListener, socket_path_beside};
use rikka_seam::{Seam, forward};
use rikka_session::toplevels;
use rikka_settings::seam::Settings;
use rikka_settings::session::replay;
use rikka_worker::terminated;

use crate::controller::{Controller, Message};
use crate::error::{Error, Result};
use crate::service::ReplayService;

const SOCKET: &str = "replay";

rikka_heap::global_allocator!();

fn main() -> ExitCode {
    rikka_heap::return_large_glibc_blocks();
    rikka_log::install("info");
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let connection = SocketClient::from_env().map_err(Error::NoSession)?;
    let compositor = connection.client();
    let settings = Settings::with_seam(replay::schema(), compositor.clone())?;
    let (sender, receiver) = mpsc::channel();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("rikka-replay-follow")
        .enable_all()
        .build()
        .map_err(Error::Workers)?;
    if let Some(changes) = settings.changes() {
        runtime.spawn(forward(changes, sender.clone(), Message::Settings));
    }
    let states = toplevels::states(&compositor);
    let ended_sender = sender.clone();
    runtime.spawn(async move {
        tokio::select! {
            _ = forward(states, ended_sender.clone(), Message::Toplevels) => {
                tracing::info!("session ended");
            }
            () = terminated() => tracing::info!("asked to end"),
        }
        if ended_sender.send(Message::Ended).is_err() {
            tracing::debug!("main loop already stopped");
        }
    });

    let mut controller = Controller::new(settings, sender.clone());
    let mut seam = Seam::new(sender);
    let context = seam.register(ReplayService)?;
    controller.publish_with(context.publisher().clone());
    let path = socket_path_beside(SOCKET).ok_or(Error::NoFolder)?;
    let _listener = SocketListener::serve(&path, seam.client()).map_err(Error::Workers)?;
    tracing::info!("listening on {}", path.display());

    while let Ok(message) = receiver.recv() {
        match message {
            Message::Call(call) => seam.dispatch(&mut controller, *call),
            Message::Settings(announcement) => controller.settings_changed(announcement),
            Message::Toplevels(state) => controller.toplevels(state),
            Message::StateChanged => controller.publish_status(),
            Message::Ended => break,
        }
    }
    runtime.shutdown_background();
    Ok(())
}
