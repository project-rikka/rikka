use http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use rikka_proton_api::offload;
use rikka_proton_cache::BlobArea;

use crate::client::PassClient;
use crate::error::Result;

const LOGOS: BlobArea = BlobArea::new("pass.logos", 16 * 1024 * 1024);
const LOGO_PATH: &str = "core/v4/images/logo";
const LOGO_SIZE: u32 = 64;
const LOGO_MODE: &str = "light";
const MAX_SCALE_UP: u32 = 4;
const FOUND_LIFETIME: SignedDuration = SignedDuration::from_hours(7 * 24);
const MISSING_LIFETIME: SignedDuration = SignedDuration::from_hours(24);
const STAMP_LEN: usize = size_of::<i64>();

struct StoredLogo {
    fetched: Timestamp,
    image: Option<Vec<u8>>,
}

impl StoredLogo {
    fn decode(stored: &[u8]) -> Option<StoredLogo> {
        let (stamp, image) = stored.split_first_chunk::<STAMP_LEN>()?;
        let fetched = Timestamp::from_second(i64::from_be_bytes(*stamp)).ok()?;
        Some(StoredLogo {
            fetched,
            image: (!image.is_empty()).then(|| image.to_vec()),
        })
    }

    fn encode(fetched: Timestamp, image: Option<&[u8]>) -> Vec<u8> {
        let image = image.unwrap_or_default();
        let mut stored = Vec::with_capacity(STAMP_LEN + image.len());
        stored.extend_from_slice(&fetched.as_second().to_be_bytes());
        stored.extend_from_slice(image);
        stored
    }

    fn is_fresh(&self, now: Timestamp) -> bool {
        let lifetime = match self.image {
            Some(_) => FOUND_LIFETIME,
            None => MISSING_LIFETIME,
        };
        now.duration_since(self.fetched) < lifetime
    }
}

impl PassClient {
    pub async fn logo(&self, domain: &str) -> Result<Option<Vec<u8>>> {
        let reader = (self.clone(), domain.to_owned());
        let stored = offload(move || reader.0.stored_logo(&reader.1)).await;
        let now = Timestamp::now();

        match stored {
            Some(fresh) if fresh.is_fresh(now) => Ok(fresh.image),
            stale => match self.fetch_logo(domain).await {
                Ok(image) => {
                    self.cache_logo(domain, now, image.as_deref());
                    Ok(image)
                }
                Err(error) => stale.map(|stored| stored.image).ok_or(error),
            },
        }
    }

    async fn fetch_logo(&self, domain: &str) -> Result<Option<Vec<u8>>> {
        let fetched = self
            .api()
            .get(LOGO_PATH)
            .query(&[("Domain", domain), ("Mode", LOGO_MODE)])
            .query(&[("Size", LOGO_SIZE), ("MaxScaleUpFactor", MAX_SCALE_UP)])
            .send_bytes()
            .await;

        match fetched {
            Ok(image) if image.is_empty() => Ok(None),
            Ok(image) => Ok(Some(Vec::from(image))),
            Err(error) if is_unknown(&error) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn stored_logo(&self, domain: &str) -> Option<StoredLogo> {
        StoredLogo::decode(&self.cache()?.blob(&LOGOS, domain)?)
    }

    fn cache_logo(&self, domain: &str, fetched: Timestamp, image: Option<&[u8]>) {
        if let Some(cache) = self.cache() {
            cache.put_blob(&LOGOS, domain, StoredLogo::encode(fetched, image));
        }
    }
}

fn is_unknown(error: &rikka_proton_api::Error) -> bool {
    matches!(
        error.status(),
        Some(StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY)
    )
}
