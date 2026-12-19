#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trend {
    pub name: String,
    pub query: String,
    pub rank: Option<u32>,
    pub context: Option<String>,
    pub volume: Option<String>,
}
