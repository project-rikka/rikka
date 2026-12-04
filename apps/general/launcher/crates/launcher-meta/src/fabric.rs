pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";

pub fn profile_url(game: &str, loader: &str) -> String {
    format!("{FABRIC_META}/versions/loader/{game}/{loader}/profile/json")
}
