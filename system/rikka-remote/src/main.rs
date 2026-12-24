mod access;
mod controller;
mod error;
mod identity;
mod language;
mod media;
mod notices;
mod options;
mod pam;
mod server;
mod service;
mod status;
mod uploads;
mod viewer;

use std::process::ExitCode;
use std::sync::mpsc;

use rikka_seam::net::{SocketClient, SocketListener, socket_path_beside};
use rikka_seam::{Seam, forward};
use rikka_settings::seam::Settings;
use rikka_settings::session::remote;
use rikka_worker::terminated;

use crate::controller::{Controller, Message};
use crate::error::{Error, Result};
use crate::language::Language;
use crate::service::RemoteService;

const SOCKET: &str = "remote";
const IO_WORKERS: usize = 2;

rikka_heap::global_allocator!();

fn main() -> ExitCode {
    rikka_heap::return_large_glibc_blocks();
    rikka_log::install("info");
    keep_priority();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn keep_priority() {
    match rikka_rtkit::keep_sys_nice_to_this_process() {
        Ok(true) => media::raise("main"),
        Ok(false) => {}
        Err(error) => tracing::warn!("cannot keep capabilities to this process: {error}"),
    }
    if let Err(error) = media::keep_gpu() {
        tracing::warn!("the GPU will work at normal priority: {error}");
    }
    if let Err(error) = rikka_rtkit::drop_sys_nice() {
        tracing::warn!("cannot drop CAP_SYS_NICE: {error}");
    }
}

fn run() -> Result<()> {
    let connection = SocketClient::from_env().map_err(Error::NoSession)?;
    let compositor = connection.client();
    let settings = Settings::with_seam(remote::schema(), compositor.clone())?;
    let (sender, receiver) = mpsc::channel();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(IO_WORKERS)
        .thread_name("rikka-remote-io")
        .enable_all()
        .build()
        .map_err(Error::Workers)?;
    if let Some(changes) = settings.changes() {
        runtime.spawn(forward(changes, sender.clone(), Message::Settings));
    }
    let ended = sender.clone();
    runtime.spawn(async move {
        tokio::select! {
            () = connection.closed() => tracing::info!("session ended"),
            () = terminated() => tracing::info!("asked to end"),
        }
        if ended.send(Message::Ended).is_err() {
            tracing::debug!("main loop already stopped");
        }
    });

    let mut language = Language::follow(compositor.clone(), runtime.handle(), sender.clone());
    let mut controller = Controller::new(
        settings,
        compositor.clone(),
        runtime.handle().clone(),
        sender.clone(),
    );
    let mut seam = Seam::new(sender);
    let context = seam.register(RemoteService)?;
    controller.publish_with(context.publisher().clone());
    let path = socket_path_beside(SOCKET).ok_or(Error::NoFolder)?;
    let _listener = SocketListener::serve(&path, seam.client()).map_err(Error::Workers)?;
    tracing::info!("listening on {}", path.display());

    while let Ok(message) = receiver.recv() {
        match message {
            Message::Call(call) => seam.dispatch(&mut controller, *call),
            Message::Settings(announcement) => controller.settings_changed(announcement),
            Message::Language(announcement) => language.changed(announcement),
            Message::Status(change) => controller.status_changed(change),
            Message::Ended => break,
        }
    }
    controller.stop();
    runtime.shutdown_background();
    Ok(())
}
