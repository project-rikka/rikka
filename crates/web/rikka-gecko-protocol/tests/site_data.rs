use rikka_gecko_protocol::rikka::extensions::GetExtensionIcon;
use rikka_gecko_protocol::rikka::storage::{GetCookies, GetSiteData, SameSite};
use serde_json::json;

use crate::support::gecko_reply;

#[test]
fn reads_site_data_and_cookies_as_rikka_storage_answers() {
    let data = gecko_reply::<GetSiteData>(json!({"cookies": 3, "usage": 40960}));
    assert_eq!((data.cookies, data.usage), (3, 40960));

    let cookies = gecko_reply::<GetCookies>(json!([
        {"name": "SID", "value": "a1", "host": ".youtube.com", "path": "/", "secure": true,
         "httpOnly": true, "expiry": 1793000000000i64, "sameSite": "lax"},
        {"name": "PREF", "value": "f6=8", "host": "www.youtube.com", "path": "/", "secure": false,
         "httpOnly": false, "expiry": null, "sameSite": "unset"},
    ]));
    assert!(cookies[0].http_only);
    assert_eq!(cookies[0].same_site, SameSite::Lax);
    assert_eq!(cookies[1].expiry, None);

    let icon = gecko_reply::<GetExtensionIcon>(json!({"mimeType": "image/png", "data": "iVBOR"}));
    assert_eq!(icon.mime_type.as_deref(), Some("image/png"));
}
