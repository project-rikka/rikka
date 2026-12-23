use std::path::PathBuf;

use serde_json::Value;

pub(crate) fn data_path(name: &str) -> PathBuf {
    PathBuf::from("tests/data").join(name)
}

pub(crate) fn data(name: &str) -> String {
    std::fs::read_to_string(data_path(name)).expect("test data is readable")
}

pub(crate) fn json(name: &str) -> Value {
    serde_json::from_str(&data(name)).expect("test data is JSON")
}
