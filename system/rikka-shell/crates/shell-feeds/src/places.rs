use futures_util::{Stream, StreamExt};
use rikka_seam::SeamClient;
use rikka_settings::Value;
use rikka_settings::seam::protocol;
use rikka_settings::session::weather::{DOMAIN, PLACE};
use rikka_weather::Place;
use rikka_worker::Observable;

#[derive(Clone)]
pub struct Places {
    saved: Observable<Vec<Place>>,
    seam: SeamClient,
}

impl Places {
    pub(crate) fn new(seam: SeamClient, saved: Vec<Place>) -> Places {
        Places {
            saved: Observable::new(saved),
            seam,
        }
    }

    pub(crate) fn keep(&self, saved: Vec<Place>) {
        self.saved.update(saved);
    }

    #[must_use]
    pub fn saved(&self) -> Vec<Place> {
        self.saved.get()
    }

    pub fn changes(&self) -> impl Stream<Item = ()> + Send + 'static {
        self.saved.changes().map(|_| ())
    }

    pub fn choose(&self, place: &Place) {
        match Value::from(place) {
            Ok(value) => self.seam.notify(protocol::set(DOMAIN, PLACE, value)),
            Err(error) => tracing::warn!("failed to choose a weather place: {error}"),
        }
    }
}

pub(crate) fn saved(values: Vec<serde_json::Value>) -> Vec<Place> {
    values.into_iter().filter_map(Place::from_setting).collect()
}

impl std::fmt::Debug for Places {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Places")
            .field("saved", &self.saved.with(Vec::len))
            .finish_non_exhaustive()
    }
}
