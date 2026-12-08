use std::path::PathBuf;

use rikka_private_bus::{BusSocket, Error, PrivateBus};
use tempfile::TempDir;

const KEYRING_BUS: &str = "unix:path=/nonexistent/keyring";

struct Machine {
    folder: TempDir,
    programs: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let folder = TempDir::new().expect("a scratch folder should be created");
        let programs = folder.path().join("programs");
        std::fs::create_dir_all(programs.join("bin")).expect("a programs folder should be created");
        std::fs::write(programs.join("bin/rikka-keyring"), "")
            .expect("a stand-in keyring program should be written");
        Machine { folder, programs }
    }

    fn bus_folder(&self) -> PathBuf {
        self.folder.path().join("bus")
    }

    fn serve(&self, socket: &BusSocket) -> Option<PrivateBus> {
        let served = PrivateBus::builder(self.bus_folder())
            .programs(&self.programs)
            .keyring_bus(KEYRING_BUS)
            .serve(socket);
        skip_without_daemon(served)
    }
}

fn skip_without_daemon(bus: rikka_private_bus::Result<PrivateBus>) -> Option<PrivateBus> {
    match bus {
        Ok(bus) => Some(bus),
        Err(error @ Error::Missing(_)) => {
            eprintln!("bus test skipped: {error}");
            None
        }
        Err(error) => panic!("the private bus should start: {error}"),
    }
}

fn bus_id(address: &str) -> String {
    zbus::block_on(async {
        let connection = zbus::connection::Builder::address(address)?.build().await?;
        zbus::fdo::DBusProxy::new(&connection)
            .await?
            .get_id()
            .await
            .map(|id| id.to_string())
            .map_err(zbus::Error::from)
    })
    .expect("a client should reach the bus at its advertised address")
}

#[test]
fn a_served_bus_advertises_its_socket_and_answers_there() {
    let machine = Machine::new();
    std::fs::create_dir_all(machine.bus_folder()).expect("the bus folder should be created");
    let socket =
        BusSocket::bind(machine.bus_folder().join("bus")).expect("the bus socket should be bound");
    let Some(bus) = machine.serve(&socket) else {
        return;
    };

    assert!(
        bus.address().starts_with(&format!("{},", socket.address())),
        "{} should name {}",
        bus.address(),
        socket.address()
    );
    assert!(!bus_id(&socket.address()).is_empty());
    assert!(!bus_id(bus.address()).is_empty());
}
