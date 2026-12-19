use std::sync::Arc;
use std::time::Duration;

use bilibili_api::live::{auth_packet, decode, heartbeat_packet};
use bilibili_api::{DanmuInfo, Error, LiveEvent, Mid, Request, Result, RoomId};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::client::Client;
use crate::runtime::handle;
use crate::session::Session;

const HEARTBEAT: Duration = Duration::from_secs(30);
const FIRST_RETRY: Duration = Duration::from_secs(2);
const LONGEST_RETRY: Duration = Duration::from_secs(60);

impl Client {
    #[must_use]
    pub fn live_feed(&self, room: RoomId) -> UnboundedReceiver<LiveEvent> {
        let (told, heard) = unbounded();
        let session = Arc::clone(self.session());
        let me = self.me().unwrap_or_default();
        handle().spawn(follow(session, room, me, told));
        heard
    }
}

async fn follow(session: Arc<Session>, room: RoomId, me: Mid, told: UnboundedSender<LiveEvent>) {
    let mut delay = FIRST_RETRY;
    while !told.is_closed() {
        match listen(&session, room, me, &told).await {
            Ok(true) => delay = FIRST_RETRY,
            Ok(false) => return,
            Err(error) => tracing::debug!("bilibili live feed of {room} dropped: {error}"),
        }
        if told.is_closed() {
            return;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(LONGEST_RETRY);
    }
}

async fn listen(
    session: &Session,
    room: RoomId,
    me: Mid,
    told: &UnboundedSender<LiveEvent>,
) -> Result<bool> {
    let info = DanmuInfo::from_json(&session.data(&Request::danmu_info(room)).await?);
    let http = rikka_net::Client::new();
    let mut socket = None;
    for host in &info.hosts {
        match http.websocket(host.as_str()).no_heartbeat().connect().await {
            Ok(connected) => {
                socket = Some(connected);
                break;
            }
            Err(error) => tracing::debug!("bilibili live host {host} refused: {error}"),
        }
    }
    let mut socket =
        socket.ok_or_else(|| Error::Unreachable("no live host answered".to_owned()))?;
    socket
        .send_binary(auth_packet(room, me, &session.buvid(), &info.token))
        .await
        .map_err(Error::unreachable)?;
    let mut beat = tokio::time::interval(HEARTBEAT);
    loop {
        tokio::select! {
            _ = beat.tick() => {
                if told.is_closed() {
                    if let Err(error) = socket.close().await {
                        tracing::debug!("failed to close the bilibili live socket: {error}");
                    }
                    return Ok(false);
                }
                socket.send_binary(heartbeat_packet()).await.map_err(Error::unreachable)?;
            }
            message = socket.recv() => match message {
                None => return Ok(true),
                Some(Err(error)) => return Err(Error::unreachable(error)),
                Some(Ok(message)) if message.is_binary() => {
                    for event in decode(message.as_bytes())? {
                        if told.unbounded_send(event).is_err() {
                            return Ok(false);
                        }
                    }
                }
                Some(Ok(_)) => {}
            },
        }
    }
}
