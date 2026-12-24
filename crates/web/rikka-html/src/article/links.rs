use std::rc::Rc;

use url::Url;

const LONGEST: usize = 500;
const TRACKING: [&str; 13] = [
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "igshid",
    "mc_cid", "mc_eid", "ref_src", "_hsenc",
];
const TRACKING_PREFIX: &str = "utm_";

#[derive(Debug)]
pub(crate) struct Links<'a> {
    address: &'a Url,
    page: String,
    site: String,
}

impl<'a> Links<'a> {
    pub(super) fn new(address: &'a Url) -> Links<'a> {
        let mut page = address.clone();
        page.set_fragment(None);
        Links {
            address,
            page: page.into(),
            site: address.origin().ascii_serialization(),
        }
    }

    pub(super) fn is_jump(&self, href: &str) -> bool {
        let href = href.trim();
        href.starts_with('#')
            || href
                .strip_prefix(self.page.as_str())
                .is_some_and(|rest| rest.starts_with('#'))
    }

    pub(crate) fn target(&self, href: &str) -> Option<Rc<str>> {
        if self.is_jump(href) {
            return None;
        }
        if is_plain_path(href) {
            return (href.len() <= LONGEST).then(|| Rc::from(href));
        }
        let mut target = self.address.join(href.trim()).ok()?;
        match target.scheme() {
            "http" | "https" => {}
            "mailto" => return Some(Rc::from(target.as_str())),
            _ => return None,
        }
        untrack(&mut target);
        let target = target.as_str();
        let within = target
            .strip_prefix(self.site.as_str())
            .filter(|path| path.starts_with('/') && !path.starts_with("//"));
        let target = within.unwrap_or(target);
        (target.len() <= LONGEST).then(|| Rc::from(target))
    }
}

fn untrack(target: &mut Url) {
    let is_tracking = |name: &str| name.starts_with(TRACKING_PREFIX) || TRACKING.contains(&name);
    let Some(query) = target.query() else {
        return;
    };
    let pairs = || {
        query
            .split('&')
            .filter(|pair| !is_tracking(pair.split('=').next().unwrap_or_default()))
    };
    if pairs().count() == query.split('&').count() {
        return;
    }
    let kept = pairs().collect::<Vec<_>>().join("&");
    target.set_query((!kept.is_empty()).then_some(kept.as_str()));
}

fn is_plain_path(href: &str) -> bool {
    let mut previous = 0;
    href.starts_with('/')
        && href.bytes().all(|byte| {
            let is_plain = match byte {
                b'/' => previous != b'/',
                b'.' => previous != b'/',
                b'-' | b'_' | b'#' | b'=' | b':' => true,
                _ => byte.is_ascii_alphanumeric(),
            };
            previous = byte;
            is_plain
        })
}
