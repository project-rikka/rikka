use std::io;
use std::time::Duration;

use rikka_net::StatusCode;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("\"{0}\" is not a web address, such as https://example.com/page")]
    Address(String),

    #[error("{0} is not on the public Internet, so it is not fetched; reach it with `curl`")]
    Private(String),

    #[error("{address} answered {status}")]
    Status { address: String, status: StatusCode },

    #[error("{address} turns automated readers away ({status}); open it in a browser instead")]
    Barred { address: String, status: StatusCode },

    #[error("{address} is over {limit} MB; download it with `curl` if it is needed")]
    TooLarge { address: String, limit: usize },

    #[error("failed to fetch {address}: {source}")]
    Fetch {
        address: String,
        #[source]
        source: rikka_net::Error,
    },

    #[error("failed to read the PDF: {0}")]
    Pdf(String),

    #[error("failed to save the page: {0}")]
    Save(#[from] io::Error),

    #[error("no Brave Search API key is set")]
    Keyless,

    #[error("Brave Search refused the API key")]
    KeyRefused,

    #[error("the monthly quota of the Brave Search API key is used up{}", until(*.resets))]
    QuotaSpent { resets: Option<Duration> },

    #[error("Brave Search is limiting requests; search again later")]
    Limited,

    #[error("Brave Search refused the query: {0}")]
    Query(String),

    #[error("failed to search: {0}")]
    Search(String),

    #[error("failed to read the Brave Search API key: {0}")]
    Keyring(#[from] rikka_secrets::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

fn until(resets: Option<Duration>) -> String {
    const HOUR: u64 = 3_600;
    const DAY: u64 = 24 * HOUR;
    match resets.map(|resets| resets.as_secs()) {
        None => String::new(),
        Some(seconds) if seconds >= DAY => {
            format!("; it renews in {} days", seconds.div_ceil(DAY))
        }
        Some(seconds) => format!("; it renews in {} hours", seconds.div_ceil(HOUR)),
    }
}
