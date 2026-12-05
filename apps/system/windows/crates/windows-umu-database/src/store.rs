use std::fmt;

const NONE: &str = "none";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Store {
    Amazon,
    Battlenet,
    Ea,
    Egs,
    Gog,
    Humble,
    Itchio,
    Steam,
    Ubisoft,
    Umu,
    ZoomPlatform,
    Other(String),
    None,
}

impl Store {
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Store::Amazon => "amazon",
            Store::Battlenet => "battlenet",
            Store::Ea => "ea",
            Store::Egs => "egs",
            Store::Gog => "gog",
            Store::Humble => "humble",
            Store::Itchio => "itchio",
            Store::Steam => "steam",
            Store::Ubisoft => "ubisoft",
            Store::Umu => "umu",
            Store::ZoomPlatform => "zoomplatform",
            Store::Other(name) => name,
            Store::None => NONE,
        }
    }
}

impl From<&str> for Store {
    fn from(name: &str) -> Store {
        let name = name.trim().to_lowercase();
        match name.as_str() {
            "amazon" => Store::Amazon,
            "battlenet" => Store::Battlenet,
            "ea" => Store::Ea,
            "egs" => Store::Egs,
            "gog" => Store::Gog,
            "humble" => Store::Humble,
            "itchio" => Store::Itchio,
            "steam" => Store::Steam,
            "ubisoft" => Store::Ubisoft,
            "umu" => Store::Umu,
            "zoomplatform" => Store::ZoomPlatform,
            NONE => Store::None,
            _ => Store::Other(name),
        }
    }
}

impl fmt::Display for Store {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}
