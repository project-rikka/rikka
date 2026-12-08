use futures_channel::mpsc::UnboundedReceiver;

use crate::client::{ActorEvent, Client};
use crate::error::{Error, Result};
use crate::session::{Globals, Root, TabDescriptor, Watcher};

#[derive(Debug)]
pub struct Connection {
    pub client: Client,
    pub root: Root,
    pub globals: Globals,
    pub descriptor: TabDescriptor,
    pub watcher: Watcher,
    pub events: UnboundedReceiver<ActorEvent>,
}

pub async fn connect_tab(runtime: rikka_web::Runtime, browser_id: u64) -> Result<Connection> {
    let (connection, packets) = runtime
        .devtools()
        .connect()
        .await
        .map_err(|error| Error::Engine(error.to_string()))?;
    let (client, _, events) = Client::connect(connection, packets).await?;
    let root = Root::new(&client);
    let globals = root.globals();
    let descriptor = root.tab(browser_id);
    let globals = globals.await?;
    let descriptor = descriptor.await?;
    let watcher = descriptor.watcher().await?;
    Ok(Connection {
        client,
        root,
        globals,
        descriptor,
        watcher,
        events,
    })
}
