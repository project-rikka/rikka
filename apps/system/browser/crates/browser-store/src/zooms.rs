use rusqlite::{OptionalExtension, params};

use crate::error::{Error, Result};
use crate::ids::ProfileId;
use crate::store::Store;
use crate::time::Timestamp;
use crate::writer::Coalesce;

#[derive(Debug, Clone, PartialEq)]
pub struct SiteZoom {
    pub host: String,
    pub zoom: f64,
}

fn host_key(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

impl Store {
    pub fn zoom(&self, profile: ProfileId, host: &str) -> Result<Option<f64>> {
        let host = host_key(host);
        self.read(|connection| {
            Ok(connection
                .prepare_cached("SELECT zoom FROM site_zooms WHERE profile_id = ?1 AND host = ?2")?
                .query_row(params![profile, host], |row| row.get(0))
                .optional()?)
        })
    }

    pub fn zooms(&self, profile: ProfileId) -> Result<Vec<SiteZoom>> {
        self.read(|connection| {
            let mut statement = connection.prepare_cached(
                "SELECT host, zoom FROM site_zooms WHERE profile_id = ?1 ORDER BY host",
            )?;
            let rows = statement.query_map([profile], |row| {
                Ok(SiteZoom {
                    host: row.get(0)?,
                    zoom: row.get(1)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub fn set_zoom(&self, profile: ProfileId, host: &str, zoom: f64) -> Result<()> {
        if !zoom.is_finite() || zoom <= 0.0 {
            return Err(Error::InvalidZoom(zoom));
        }
        let host = host_key(host);
        let changed_at = Timestamp::now();
        self.write_behind(
            Some(Coalesce::Zoom(profile, host.clone())),
            move |connection, _| {
                connection
                    .prepare_cached(
                        "INSERT INTO site_zooms (profile_id, host, zoom, changed_at) \
                         VALUES (?1, ?2, ?3, ?4) \
                         ON CONFLICT (profile_id, host) DO UPDATE SET zoom = excluded.zoom, \
                         changed_at = excluded.changed_at",
                    )?
                    .execute(params![profile, host, zoom, changed_at])?;
                Ok(())
            },
        );
        Ok(())
    }

    pub fn clear_zoom(&self, profile: ProfileId, host: &str) {
        let host = host_key(host);
        self.write_behind(
            Some(Coalesce::Zoom(profile, host.clone())),
            move |connection, _| {
                connection
                    .prepare_cached("DELETE FROM site_zooms WHERE profile_id = ?1 AND host = ?2")?
                    .execute(params![profile, host])?;
                Ok(())
            },
        );
    }
}
