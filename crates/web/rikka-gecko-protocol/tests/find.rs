use rikka_gecko_protocol::geckoview::find::{FindInPage, FindResult};
use rikka_gecko_protocol::geckoview::geometry::Rect;
use serde_json::{Value, json};

use crate::support::gecko_reply;

#[test]
fn find_results_decode_as_the_finder_listener_builds_them() {
    let cases: [(Value, bool, i32, Option<Rect>); 2] = [
        (
            json!({
                "found": true,
                "wrapped": false,
                "current": 2,
                "total": 7,
                "searchString": "rikka",
                "linkURL": null,
                "clientRect": {"left": 10, "top": 20, "right": 60, "bottom": 34},
                "flags": {"backwards": false, "linksOnly": false, "matchCase": true, "wholeWord": false},
            }),
            true,
            7,
            Some(Rect {
                left: 10.0,
                top: 20.0,
                right: 60.0,
                bottom: 34.0,
            }),
        ),
        (
            json!({
                "found": false,
                "wrapped": false,
                "current": 0,
                "total": 0,
                "searchString": "absent",
                "linkURL": null,
                "clientRect": null,
                "flags": {"backwards": true, "matchCase": false, "wholeWord": false},
            }),
            false,
            0,
            None,
        ),
    ];
    for (data, found, total, rect) in cases {
        let result: FindResult = gecko_reply::<FindInPage>(data);
        assert_eq!(
            (result.found, result.total, result.client_rect),
            (found, total, rect)
        );
    }
}
