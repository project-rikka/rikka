use files_core::Location;
use zbus::Connection;

use crate::request::Reveal;
use crate::{DESKTOP_NAME, DESKTOP_PATH};

pub fn show(reveal: &Reveal, startup_id: &str) -> zbus::Result<()> {
    let method = match reveal {
        Reveal::Folders(_) => "ShowFolders",
        Reveal::Items(_) => "ShowItems",
        Reveal::Properties(_) => "ShowItemProperties",
    };
    let uris: Vec<&str> = reveal.targets().iter().map(Location::as_str).collect();
    zbus::block_on(async {
        let connection = Connection::session().await?;
        connection
            .call_method(
                Some(DESKTOP_NAME),
                DESKTOP_PATH,
                Some(DESKTOP_NAME),
                method,
                &(uris, startup_id),
            )
            .await?;
        Ok(())
    })
}
