use futures_util::future::join_all;
use rikka_mcp::protocol::{NotificationFilter, method};
use rikka_mcp::{Client, Notes, WeakClient};

use crate::listing::Lister;
use crate::watch::Watch;

#[derive(Clone, Copy)]
enum Listing {
    Tools,
    Prompts,
    Resources,
}

impl Listing {
    fn what(self) -> &'static str {
        match self {
            Listing::Tools => "tool(s)",
            Listing::Prompts => "prompt(s)",
            Listing::Resources => "resource(s)",
        }
    }

    fn followed(filter: &NotificationFilter) -> Vec<Listing> {
        [
            (filter.tools_list_changed, Listing::Tools),
            (filter.prompts_list_changed, Listing::Prompts),
            (filter.resources_list_changed, Listing::Resources),
        ]
        .into_iter()
        .filter_map(|(followed, listing)| followed.then_some(listing))
        .collect()
    }
}

pub(crate) struct Watcher {
    lister: Lister,
    watch: Watch,
}

impl Watcher {
    pub(crate) fn new(lister: Lister, watch: &Watch) -> Watcher {
        Watcher {
            lister,
            watch: watch.clone(),
        }
    }

    pub(crate) async fn follow(self, client: WeakClient, mut notes: Notes) {
        while let Some(note) = notes.recv().await {
            let Some(connection) = client.upgrade() else {
                return;
            };
            match note.method.as_str() {
                method::TOOLS_LIST_CHANGED => {
                    self.relist(&connection, &[Listing::Tools]).await;
                }
                method::PROMPTS_LIST_CHANGED => {
                    self.relist(&connection, &[Listing::Prompts]).await;
                }
                method::RESOURCES_LIST_CHANGED => {
                    self.relist(&connection, &[Listing::Resources]).await;
                }
                method::SUBSCRIPTIONS_ACKNOWLEDGED => {
                    let followed = note
                        .params
                        .and_then(|params| params.get("notifications").cloned())
                        .and_then(|filter| {
                            serde_json::from_value::<NotificationFilter>(filter).ok()
                        })
                        .unwrap_or_default();
                    self.relist(&connection, &Listing::followed(&followed))
                        .await;
                }
                method::PROGRESS | method::MESSAGE => {
                    tracing::debug!(
                        "MCP server \"{}\" reports {}",
                        self.lister.label(),
                        note.params.unwrap_or_default()
                    );
                }
                other => {
                    tracing::debug!(
                        "MCP server \"{}\" notifies of {other}, which is not followed",
                        self.lister.label()
                    );
                }
            }
        }
    }

    async fn relist(&self, client: &Client, listings: &[Listing]) {
        let relisted = join_all(listings.iter().map(|listing| async move {
            let count = match listing {
                Listing::Tools => self.lister.tools(client).await,
                Listing::Prompts => self.lister.prompts(client).await,
                Listing::Resources => self.lister.resources(client).await,
            };
            (listing.what(), count)
        }))
        .await;
        for (what, count) in relisted {
            self.relisted(what, count);
        }
    }

    fn relisted(&self, what: &str, relisted: Result<usize, String>) {
        let label = self.lister.label();
        match relisted {
            Ok(count) => {
                tracing::info!("MCP server \"{label}\" now offers {count} {what}");
                self.watch.say(label);
            }
            Err(reason) => {
                tracing::warn!("failed to refresh {what} of MCP server \"{label}\": {reason}");
            }
        }
    }
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Watcher")
            .field("label", &self.lister.label())
            .finish_non_exhaustive()
    }
}
