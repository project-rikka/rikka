use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConnectionId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connect {
    pub connection: ConnectionId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SendPacket {
    pub connection: ConnectionId,
    pub packet: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disconnect {
    pub connection: ConnectionId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Packet {
    pub connection: ConnectionId,
    pub packet: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Closed {
    pub connection: ConnectionId,
}

events! {
    Connect: "Rikka:DevTools:Connect" => ForGecko -> ();
    SendPacket: "Rikka:DevTools:Send" => ForGecko -> ();
    Disconnect: "Rikka:DevTools:Disconnect" => ForGecko -> ();
    Packet: "Rikka:DevTools:Packet" => ForEmbedder;
    Closed: "Rikka:DevTools:Closed" => ForEmbedder;
}
