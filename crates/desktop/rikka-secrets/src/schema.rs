pub use rikka_secrets_protocol::names::SCHEMA_ATTRIBUTE as ATTRIBUTE;

pub const LLM: &str = "os.rikka.Llm";
pub const MCP: &str = "os.rikka.Mcp";
pub const DISCORD: &str = "os.rikka.Discord";
pub const MUSIC: &str = "os.rikka.Music";
pub const PROTON: &str = "os.rikka.Proton";
pub const REMOTE: &str = "os.rikka.Remote";
pub const TWITTER: &str = "os.rikka.Twitter";
pub const PIXIV: &str = "os.rikka.Pixiv";
pub const BILIBILI: &str = "os.rikka.Bilibili";
pub const WEB_SEARCH: &str = "os.rikka.WebSearch";

pub const ALL: [&str; 10] = [
    LLM, MCP, DISCORD, MUSIC, PROTON, REMOTE, TWITTER, PIXIV, BILIBILI, WEB_SEARCH,
];
