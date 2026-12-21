use std::collections::HashSet;

use rikka_app::prelude::*;
use social_kit::{Alert, Saved, Thread, newest_first};
use social_workspace::{PaneId, Shown};

use crate::social::Social;

impl Social {
    pub(crate) fn slug(&self, service: &str) -> Option<&'static str> {
        self.surface(service).map(|surface| surface.service().slug)
    }

    pub(crate) fn threads(&self) -> Vec<Thread> {
        let mut threads: Vec<Thread> = self
            .services
            .iter()
            .flat_map(|surface| surface.inbox())
            .collect();
        newest_first(&mut threads);
        threads
    }

    pub(crate) fn unread_threads(&self) -> u32 {
        self.services
            .iter()
            .map(|surface| surface.unread_threads())
            .sum()
    }

    pub(crate) fn alerts(&self) -> Vec<Alert> {
        let mut alerts: Vec<Alert> = self
            .services
            .iter()
            .flat_map(|surface| surface.alerts())
            .collect();
        alerts.sort_by_key(|alert| std::cmp::Reverse(alert.at));
        alerts
    }

    pub(crate) fn is_unread(&self, alert: &Alert) -> bool {
        alert.unread && !self.has_read(&alert.key())
    }

    fn has_read(&self, key: &str) -> bool {
        self.read_alerts.read();
        self.layouts.has_read(key)
    }

    pub(crate) fn is_fresh(&self, alert: &Alert) -> bool {
        let key = alert.key();
        (alert.unread && !self.has_read(&key)) || self.fresh_alerts.contains(&key)
    }

    pub(crate) fn unseen_alerts(&self) -> u32 {
        let listed = self
            .services
            .iter()
            .flat_map(|surface| surface.alerts())
            .filter(|alert| self.is_unread(alert))
            .count() as u32;
        let unlisted: u32 = self
            .services
            .iter()
            .map(|surface| surface.unlisted_alerts())
            .sum();
        listed + unlisted
    }

    pub(crate) fn watch_alerts(&mut self) {
        let watching = self
            .panes
            .values()
            .any(|pane| *pane.shown() == Shown::Alerts);
        if watching == self.watching_alerts {
            return;
        }
        self.watching_alerts = watching;
        let unread: HashSet<String> = self
            .alerts()
            .iter()
            .filter(|alert| self.is_unread(alert))
            .map(Alert::key)
            .collect();
        let fresh = match watching {
            true => unread.clone(),
            false => HashSet::new(),
        };
        if *self.fresh_alerts != fresh {
            self.fresh_alerts.set(fresh);
        }
        if self.layouts.mark_read(unread) {
            self.read_alerts.changed();
            self.save_soon();
        }
        for surface in &mut self.services {
            surface.see_alerts();
        }
    }

    pub(crate) fn saved_items(&self) -> &[Saved] {
        self.saved.read();
        self.saves.items()
    }

    pub(crate) fn keepable(&self, pane: PaneId) -> Option<Saved> {
        let held = self.shown(pane).held()?;
        self.surface(held.service)?.keepable(held.view)
    }

    pub(crate) fn is_kept(&self, saved: &Saved) -> bool {
        self.saved.read();
        self.saves.contains(&saved.address.url)
    }

    pub(crate) fn toggle_kept(&mut self, pane: PaneId) {
        let Some(mut saved) = self.keepable(pane) else {
            return;
        };
        if self.saves.contains(&saved.address.url) {
            self.unkeep(saved.address.url.clone());
            return;
        }
        saved.at = rikka_types::unix_millis().cast_signed();
        let address = saved.address.clone();
        let service = saved.service.clone();
        self.saves.add(saved);
        self.saves_changed();
        if let Some(surface) = self
            .services
            .iter_mut()
            .find(|surface| surface.service().slug == service)
        {
            surface.keep(&address, true);
        }
    }

    pub(crate) fn unkeep(&mut self, url: String) {
        let Some(removed) = self.saves.remove(&url) else {
            return;
        };
        motion::reshape();
        self.saves_changed();
        if let Some(surface) = self
            .services
            .iter_mut()
            .find(|surface| surface.service().slug == removed.service)
        {
            surface.keep(&removed.address, false);
        }
    }

    fn saves_changed(&mut self) {
        self.saved.changed();
        if let Err(error) = self.saves.save() {
            tracing::warn!("failed to save kept items: {error}");
        }
    }

    pub(crate) fn refresh_saves(&mut self) {
        let keeping: Vec<social_surface::Keeping> = self
            .services
            .iter()
            .flat_map(|surface| surface.kept())
            .collect();
        unscoped(|| {
            for kept in keeping {
                spawn(kept, |social: &mut Social, found: Vec<Saved>| {
                    if social.saves.adopt(found) > 0 {
                        social.saves_changed();
                    } else {
                        skip_view();
                    }
                });
            }
        });
    }

    pub(crate) fn open_alert(&mut self, alert: &Alert) {
        let Some(surface) = self.surface_mut(alert.service) else {
            return;
        };
        surface.alert_opened(alert);
        let service = surface.service().slug;
        self.open_address(service, alert.address.clone(), true);
    }

    pub(crate) fn open_saved(&mut self, saved: &Saved) {
        if let Some(service) = self.slug(&saved.service) {
            self.open_address(service, saved.address.clone(), true);
        }
    }
}
