use std::sync::{Arc, Weak};

use rikka_mcp::protocol::{NotificationFilter, Tool, method};
use rikka_mcp::{Failure, Greeting};
use tokio::sync::mpsc;

use super::{App, Catalogue, Described};
use crate::endpoint::{self, Endpoint};

const CLIENT_NAME: &str = "rikka-assist";

const RUNTIME_NAME: &str = "rikka-assist-apps";

pub(super) fn start(catalogue: &Arc<Catalogue>) {
    let Some(folder) = endpoint::folder() else {
        return tracing::info!("no session folder, app tools are unavailable");
    };
    if let Err(error) = endpoint::prepare(&folder) {
        return tracing::warn!(
            "failed to create app tools directory {}: {error}",
            folder.display()
        );
    }
    let runtime = match endpoint::runtime(RUNTIME_NAME) {
        Ok(runtime) => runtime,
        Err(error) => return tracing::warn!("failed to start reaching app tools: {error}"),
    };
    let (watcher, appeared) = match endpoint::appearing(&folder) {
        Ok(appearing) => appearing,
        Err(error) => {
            return tracing::warn!("failed to watch {} for apps: {error}", folder.display());
        }
    };
    *catalogue.watcher.lock() = Some(watcher);

    let present = endpoint::listed(&folder);
    runtime.spawn(watching(Arc::downgrade(catalogue), present, appeared));
    *catalogue.runtime.lock() = Some(runtime);
}

async fn watching(
    catalogue: Weak<Catalogue>,
    present: Vec<Endpoint>,
    mut appeared: mpsc::UnboundedReceiver<Endpoint>,
) {
    for endpoint in present {
        reach(&catalogue, endpoint);
    }
    while let Some(endpoint) = appeared.recv().await {
        reach(&catalogue, endpoint);
    }
}

fn reach(catalogue: &Weak<Catalogue>, endpoint: Endpoint) {
    let Some(live) = catalogue.upgrade() else {
        return;
    };
    if !live.begins_reaching(endpoint.path()) {
        return;
    }
    tokio::spawn(attend(catalogue.clone(), endpoint));
}

async fn attend(catalogue: Weak<Catalogue>, endpoint: Endpoint) {
    if let Err(failure) = followed(&catalogue, &endpoint).await {
        tracing::debug!(
            "stopped following the app tools at {}: {failure}",
            endpoint.path().display()
        );
    }
    if let Some(live) = catalogue.upgrade() {
        live.left(endpoint.path());
    }
}

async fn followed(catalogue: &Weak<Catalogue>, endpoint: &Endpoint) -> Result<(), Failure> {
    let (client, mut notes, greeting) = endpoint.client(CLIENT_NAME).await?;
    client.follow(NotificationFilter {
        tools_list_changed: true,
        ..NotificationFilter::default()
    });

    loop {
        let described = described(&greeting, client.list_all::<Tool>().await?);
        let Some(live) = catalogue.upgrade() else {
            return Ok(());
        };
        live.arrived(endpoint.path(), described, &client);
        drop(live);
        loop {
            let Some(note) = notes.recv().await else {
                return Ok(());
            };
            if matches!(
                note.method.as_str(),
                method::TOOLS_LIST_CHANGED | method::SUBSCRIPTIONS_ACKNOWLEDGED
            ) {
                break;
            }
        }
    }
}

fn described(greeting: &Greeting, tools: Vec<Tool>) -> Described {
    let info = greeting.server_info.clone().unwrap_or_default();
    Described {
        app: App::new(
            &info.name,
            info.named(),
            info.description.as_deref().unwrap_or_default(),
        ),
        instructions: greeting.instructions.clone().unwrap_or_default(),
        tools,
    }
}
