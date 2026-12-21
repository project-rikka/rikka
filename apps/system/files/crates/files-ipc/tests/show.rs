use std::sync::{Arc, mpsc};

use files_core::Location;
use files_ipc::{Request, Reveal};
use rikka_test_bus::{PrivateBus, TIMEOUT};

#[test]
fn show_reaches_the_serving_file_manager() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let reveal = Reveal::Items(vec![Location::from_path("/etc/hostname")]);

    assert!(
        files_ipc::show(&reveal, "").is_err(),
        "nobody serves FileManager1 yet"
    );

    let (heard, hearing) = mpsc::channel();
    let _service = files_ipc::start(Arc::new(move |request: Request| {
        heard.send(request).ok();
    }))
    .expect("FileManager1 is served");
    files_ipc::show(&reveal, "token").expect("FileManager1 answers");

    let request = hearing.recv_timeout(TIMEOUT).expect("the request arrives");
    assert_eq!(
        request,
        Request {
            reveal,
            activation_token: Some("token".to_owned()),
        }
    );
}
