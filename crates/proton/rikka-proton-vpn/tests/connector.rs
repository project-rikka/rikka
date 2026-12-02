use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream;
use rikka_proton_vpn::{
    ConnectionState, Connector, Credentials, KeyPair, Protocol, Result, ServerQuery, TunnelControl,
    TunnelEvent, TunnelEvents, TunnelPlan, VpnClient, VpnConnection,
};
use serde_json::json;

use crate::support::agent::{Agent, Pki};
use crate::support::logical;
use rikka_test_proton::{Record, Request, api, not_found, response};

const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
struct Tunnels {
    opened_tunnels: Arc<Mutex<Vec<(String, TunnelPlan)>>>,
    renewed: Arc<Mutex<Vec<TunnelPlan>>>,
    closed: Arc<Mutex<Vec<String>>>,
}

impl TunnelControl for Tunnels {
    type Tunnel = String;

    fn supports(&self, protocol: Protocol) -> bool {
        protocol != Protocol::OpenVpnTcp
    }

    async fn open(&self, name: &str, plan: &TunnelPlan) -> Result<(String, TunnelEvents)> {
        self.opened_tunnels
            .lock()
            .unwrap()
            .push((name.to_owned(), plan.clone()));
        let events = stream::iter([TunnelEvent::Connecting, TunnelEvent::Up])
            .chain(stream::pending())
            .boxed();
        Ok((name.to_owned(), events))
    }

    async fn renew(&self, _tunnel: &String, _name: &str, plan: &TunnelPlan) -> Result<()> {
        self.renewed.lock().unwrap().push(plan.clone());
        Ok(())
    }

    async fn close(&self, tunnel: String) -> Result<()> {
        self.closed.lock().unwrap().push(tunnel);
        Ok(())
    }
}

struct Harness {
    connector: Connector<Tunnels>,
    tunnels: Tunnels,
    agent: Agent,
    record: Record,
}

async fn start_harness(tier: u8) -> Harness {
    let pki = Arc::new(Pki::new());
    let keys = KeyPair::generate();
    let issuer = (pki.clone(), keys.clone());
    let record = Record::default();
    let noted = record.clone();
    let api = api(move |request: Request| {
        noted.push(&request);
        match request.route() {
            ("GET", "/vpn/v2") => response(
                200,
                json!({"Code": 1000, "VPN": {
                    "Name": "person",
                    "Password": "tunnel-password",
                    "MaxTier": tier,
                    "MaxConnect": 10
                }})
                .to_string(),
            ),
            ("GET", "/vpn/v2/clientconfig") => response(200, r#"{"Code":1000}"#),
            ("POST", "/vpn/v1/certificate") => {
                response(200, issuer.0.certificate_json(&issuer.1).to_string())
            }
            _ => not_found(),
        }
    })
    .await;

    let agent = pki.agent().await;
    let tunnels = Tunnels::default();
    let connector = Connector::new(VpnClient::new(api), tunnels.clone())
        .credentials(Credentials::new(keys.clone()))
        .agent_address(agent.address)
        .agent_roots(pki.roots.clone());

    Harness {
        connector,
        tunnels,
        agent,
        record,
    }
}

async fn wait_for_state(
    connection: &mut VpnConnection,
    predicate: impl Fn(&ConnectionState) -> bool,
) {
    let mut watched = connection.watch();
    tokio::time::timeout(TIMEOUT, watched.wait_for(|state| predicate(state)))
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_lifecycle() {
    let mut stage = start_harness(2).await;
    let servers = [logical(json!({}))];

    let mut connection = stage
        .connector
        .connect(&servers, &ServerQuery::fastest())
        .await
        .unwrap();

    let mut peer = stage.agent.peer().await;
    peer.send(json!({"status": {
        "state": "connected",
        "connection-details": {"device-ip": "1.2.3.4", "server-ipv4": "5.6.7.8"}
    }}))
    .await;
    wait_for_state(&mut connection, |state| match state {
        ConnectionState::Connected {
            status: Some(status),
            ..
        } => status.connection.is_some(),
        _ => false,
    })
    .await;

    let ConnectionState::Connected { server, .. } = connection.state() else {
        panic!("expected connected state");
    };
    assert_eq!(server.name, "CH#1");
    assert_eq!(server.entry_ip, "185.159.157.1");
    assert_eq!(server.port, 443);
    let opened_tunnels = stage.tunnels.opened_tunnels.lock().unwrap().clone();
    assert_eq!(opened_tunnels[0].0, "Proton VPN CH#1");
    let TunnelPlan::WireGuard(config) = &opened_tunnels[0].1 else {
        panic!("expected WireGuard tunnel");
    };
    assert_eq!(config.endpoint(), "185.159.157.1:443");
    assert_eq!(
        stage.record.matching("POST", "/vpn/v1/certificate").len(),
        1
    );

    connection.disconnect().await;
    assert_eq!(
        stage.tunnels.closed.lock().unwrap().clone(),
        vec!["Proton VPN CH#1".to_owned()]
    );
}
