mod schedule;
mod sun;
mod temperature;

use jiff::Timestamp;

fn at(text: &str) -> Timestamp {
    text.parse().expect("a valid RFC 3339 timestamp")
}
