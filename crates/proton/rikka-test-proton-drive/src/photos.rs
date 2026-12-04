use serde_json::{Value, json};

use rikka_test_proton::{ADDRESS_ID, EMAIL, Request, ResponseFuture, json_response};

use crate::digest::{lookup_hash, sha1_hex};
use crate::ids::{ALBUM, CONTENT, COPIED, DUPLICATE, ROOT, SHARE, SHOT_BURST, VOLUME};
use crate::state::{ALBUM_KIND, DriveState, Link, refused, text};

const COPY: &str = "POST /drive/volumes/elsewhere/links/shot/copy";

pub(crate) fn respond(state: &mut DriveState, request: &Request) -> Option<ResponseFuture> {
    let (method, path) = request.route();
    Some(match (method, path) {
        ("GET", "/drive/v2/shares/photos") => json_response(
            200,
            &json!({
                "Code": 1000,
                "Volume": {"VolumeID": VOLUME, "UsedSpace": 0},
                "Share": {"ShareID": SHARE, "CreatorEmail": EMAIL, "AddressID": ADDRESS_ID},
            }),
        ),
        ("POST", "/drive/volumes/volume/photos/duplicates") => {
            json_response(200, &duplicates(&state.fixture.root_hash.secret))
        }
        ("POST", "/drive/photos/volumes/volume/albums") => create_album(state, &request.json()),
        ("POST", "/drive/volumes/elsewhere/links/shot/copy") => {
            if state.request_count(COPY) == 1 {
                return Some(refused(2000, json!({"Missing": [SHOT_BURST]})));
            }
            json_response(200, &json!({"Code": 1000, "LinkID": COPIED}))
        }
        _ => return None,
    })
}

fn create_album(state: &mut DriveState, body: &Value) -> ResponseFuture {
    let sent = &body["Link"];
    state.insert(
        Link::sent(ALBUM, Some(ROOT.to_owned()), ALBUM_KIND, sent)
            .with_hash_key(text(&sent["NodeHashKey"])),
    );
    json_response(
        200,
        &json!({"Code": 1000, "Album": {"Link": {"LinkID": ALBUM}}}),
    )
}

fn duplicates(root_hash: &[u8]) -> Value {
    let name = lookup_hash(root_hash, "beach.jpg");
    let content = lookup_hash(root_hash, &sha1_hex(CONTENT));
    json!({
        "Code": 1000,
        "DuplicateHashes": [
            {"Hash": name, "ContentHash": content, "LinkState": 1, "LinkID": DUPLICATE, "RevisionID": "r", "ClientUID": null},
            {"Hash": name, "ContentHash": "another-content", "LinkState": 1, "LinkID": "cousin", "RevisionID": "r", "ClientUID": null},
            {"Hash": name, "ContentHash": content, "LinkState": 2, "LinkID": "binned", "RevisionID": "r", "ClientUID": null},
        ],
    })
}
