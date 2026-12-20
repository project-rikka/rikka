use std::sync::Arc;
use std::time::SystemTime;

use futures_util::StreamExt;
use rikka_worker::{AsyncWallAlarm, Observable};
use tokio::sync::mpsc;

use crate::air::Air;
use crate::cache::{self, Cache, CacheEntry};
use crate::error::{Error, Result};
use crate::fetch::{Fetcher, parsed};
use crate::open_meteo::{air, forecast};
use crate::place::{Place, rounded};
use crate::report::Report;
use crate::schedule::{AIR_LIFE, FORECAST_LIFE, Schedule};
use crate::weather::{Online, Order, State};

pub(crate) struct Forecaster {
    fetcher: Fetcher,
    cache: &'static Cache,
    state: Observable<State>,
    schedule: Schedule,
    air: Option<CacheEntry>,
    alarm: AsyncWallAlarm,
    armed: Option<SystemTime>,
    online: Option<Online>,
    reachable: Option<bool>,
}

impl Forecaster {
    pub(crate) fn new(
        state: Observable<State>,
        alarm: AsyncWallAlarm,
        online: Option<Online>,
    ) -> Result<Forecaster> {
        Ok(Forecaster {
            fetcher: Fetcher::new()?,
            cache: Cache::shared(),
            state,
            schedule: Schedule::default(),
            air: None,
            alarm,
            armed: None,
            online,
            reachable: None,
        })
    }

    pub(crate) async fn run(
        mut self,
        mut orders: mpsc::UnboundedReceiver<Order>,
        place: Option<Place>,
    ) {
        self.aim(place);
        loop {
            if self.place().is_some()
                && self.reachable != Some(false)
                && self.schedule.due(SystemTime::now())
            {
                self.refresh().await;
            }
            self.arm();
            tokio::select! {
                order = orders.recv() => match order {
                    Some(Order::Place(place)) => self.aim(place),
                    Some(Order::Refresh) => self.schedule.soon(),
                    Some(Order::Stop) | None => return,
                },
                reachable = next_reach(&mut self.online) => self.set_reachable(reachable),
                () = rang(&self.alarm) => self.armed = None,
            }
        }
    }

    fn arm(&mut self) {
        let needed = match self.place().is_some() && self.reachable != Some(false) {
            true => self.schedule.next(),
            false => None,
        };
        if needed == self.armed {
            return;
        }
        let alarm = &self.alarm;
        let armed = match needed {
            Some(at) => alarm.arm(at),
            None => alarm.disarm(),
        };
        match armed {
            Ok(()) => self.armed = needed,
            Err(error) => tracing::warn!("failed to schedule next forecast: {error}"),
        }
    }

    fn set_reachable(&mut self, reachable: Option<bool>) {
        let Some(reachable) = reachable else {
            self.online = None;
            self.reachable = None;
            return;
        };
        let regained = reachable && self.reachable != Some(true);
        self.reachable = Some(reachable);
        if regained && self.schedule.failing() {
            self.schedule.soon();
        }
    }

    fn place(&self) -> Option<Place> {
        self.state.with(|state| state.place.clone())
    }

    fn publish(&self, change: impl FnOnce(&mut State)) {
        self.state.modify(|state| {
            let before = state.clone();
            change(state);
            *state != before
        });
    }

    fn aim(&mut self, place: Option<Place>) {
        self.schedule.soon();
        self.air = None;
        let report = place.as_ref().and_then(|place| self.cached_report(place));
        if let Some(report) = &report {
            self.schedule.fetched(report.fetched_at);
        }
        self.publish(|state| {
            state.place = place;
            state.report = report.map(Arc::new);
            state.refreshing = false;
            state.error = None;
        });
    }

    fn cached_report(&self, place: &Place) -> Option<Report> {
        let (latitude, longitude) = (rounded(place.latitude), rounded(place.longitude));
        let entry = self
            .cache
            .read(&cache::key("forecast", latitude, longitude))?;
        let air = self
            .cache
            .read(&cache::key("air", latitude, longitude))
            .and_then(|entry| parsed::<air::Answer>(&entry.body).ok()?.into_air());
        let mut report = parsed::<forecast::Forecast>(&entry.body)
            .ok()?
            .into_report(place.clone(), entry.fetched())?;
        report.air = air;
        Some(report)
    }

    async fn refresh(&mut self) {
        let Some(place) = self.place() else {
            return;
        };
        let now = SystemTime::now();
        match self.fetched(&place, now).await {
            Ok(report) => {
                self.schedule.fetched(report.fetched_at);
                self.publish(|state| {
                    state.refreshing = false;
                    state.error = None;
                    if state.place.as_ref() == Some(&place) {
                        state.report = Some(Arc::new(report));
                    }
                });
            }
            Err(error) => {
                tracing::debug!("failed to fetch weather: {error}");
                self.schedule.failed(now);
                self.publish(|state| {
                    state.refreshing = false;
                    state.error = Some(error);
                });
            }
        }
    }

    async fn fetched(&mut self, place: &Place, now: SystemTime) -> Result<Report> {
        let (latitude, longitude) = (rounded(place.latitude), rounded(place.longitude));
        let key = cache::key("forecast", latitude, longitude);
        let entry = match self.cache.read(&key) {
            Some(entry) if entry.younger_than(FORECAST_LIFE, now) => entry,
            _ => {
                self.publish(|state| state.refreshing = true);
                let body = self.fetcher.forecast(latitude, longitude).await?;
                let entry = CacheEntry::new(now, body);
                self.cache.write(&key, &entry);
                entry
            }
        };
        let mut report = parsed::<forecast::Forecast>(&entry.body)?
            .into_report(place.clone(), entry.fetched())
            .ok_or_else(|| Error::Unreadable("the forecast has no current conditions".into()))?;
        report.air = self.air(latitude, longitude, now).await;
        Ok(report)
    }

    async fn air(&mut self, latitude: f64, longitude: f64, now: SystemTime) -> Option<Air> {
        let key = cache::key("air", latitude, longitude);
        let fresh = |entry: &CacheEntry| entry.younger_than(AIR_LIFE, now);
        if !self.air.as_ref().is_some_and(fresh) {
            self.air = match self.cache.read(&key) {
                Some(entry) if fresh(&entry) => Some(entry),
                cached => match self.fetcher.air(latitude, longitude).await {
                    Ok(body) => {
                        let entry = CacheEntry::new(now, body);
                        self.cache.write(&key, &entry);
                        Some(entry)
                    }
                    Err(error) => {
                        tracing::debug!("failed to fetch air quality: {error}");
                        cached
                    }
                },
            };
        }
        parsed::<air::Answer>(&self.air.as_ref()?.body)
            .ok()?
            .into_air()
    }
}

async fn next_reach(online: &mut Option<Online>) -> Option<bool> {
    match online {
        Some(stream) => stream.next().await,
        None => std::future::pending().await,
    }
}

async fn rang(alarm: &AsyncWallAlarm) {
    if let Err(error) = alarm.expired().await {
        tracing::warn!("failed to read system time: {error}");
        std::future::pending::<()>().await;
    }
}
