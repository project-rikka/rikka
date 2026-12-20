use std::time::Duration;

use rikka_seam::SeamClient;
use rikka_seam::net::SocketClient;
use rikka_session::activation::ActivationClient;
use rikka_session::agents::{self, AgentId, AgentsClient, Opening};

const MINTING: Duration = Duration::from_secs(2);
const OPENING: Duration = Duration::from_secs(5);

pub(crate) fn open(seam: &SeamClient, agent: AgentId) {
    let token = ActivationClient::new(seam.clone())
        .mint_unattributed()
        .blocking_wait(MINTING);
    let Some(path) = agents::socket_path() else {
        return;
    };
    let socket = match SocketClient::connect(&path) {
        Ok(socket) => socket,
        Err(error) => {
            tracing::warn!("cannot reach the agents in {}: {error}", path.display());
            return;
        }
    };
    let opened = AgentsClient::new(socket.client()).open(&Opening { agent, token });
    match rikka_worker::block_on_timeout(opened, OPENING) {
        Some(Ok(_)) => {}
        Some(Err(error)) => tracing::warn!("failed to open an agent's thread: {error}"),
        None => tracing::warn!("timed out opening an agent's thread"),
    }
}
