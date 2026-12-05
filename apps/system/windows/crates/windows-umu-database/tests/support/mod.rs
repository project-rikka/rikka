use windows_umu_database::Database;

pub(crate) const DATABASE: &str = "/umu-database.csv";

const FIXTURE_PATH: &str =
    "apps/system/windows/crates/windows-umu-database/tests/data/umu-database.csv";

pub(crate) fn fixture() -> Vec<u8> {
    std::fs::read(FIXTURE_PATH).expect("fixture is readable")
}

pub(crate) fn database() -> Database {
    Database::parse(fixture()).expect("fixture parses")
}
