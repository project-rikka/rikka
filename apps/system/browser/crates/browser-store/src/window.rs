use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::ids::SpaceId;
use crate::store::Store;
use crate::writer::Coalesce;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    pub active_space: Option<SpaceId>,
    pub bounds: Option<WindowBounds>,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowBounds {
    pub width: u32,
    pub height: u32,
}

impl Store {
    pub fn save_window(&self, window: WindowState) {
        self.write_behind(Some(Coalesce::Window), move |connection, _| {
            write(connection, &window)
        });
    }

    pub fn last_window(&self) -> Result<Option<WindowState>> {
        self.read(read)
    }
}

fn write(connection: &Connection, window: &WindowState) -> Result<()> {
    connection
        .prepare_cached(
            "INSERT OR REPLACE INTO last_window (id, active_space, width, height, maximized) \
             VALUES (1, (SELECT id FROM spaces WHERE id = ?1), ?2, ?3, ?4)",
        )?
        .execute(params![
            window.active_space,
            window.bounds.map(|bounds| bounds.width),
            window.bounds.map(|bounds| bounds.height),
            window.maximized
        ])?;
    Ok(())
}

fn read(connection: &Connection) -> Result<Option<WindowState>> {
    let window = connection
        .prepare_cached("SELECT active_space, width, height, maximized FROM last_window")?
        .query_row([], |row| {
            let width: Option<u32> = row.get(1)?;
            let height: Option<u32> = row.get(2)?;
            Ok(WindowState {
                active_space: row.get(0)?,
                bounds: width
                    .zip(height)
                    .map(|(width, height)| WindowBounds { width, height }),
                maximized: row.get(3)?,
            })
        })
        .optional()?;
    Ok(window)
}
