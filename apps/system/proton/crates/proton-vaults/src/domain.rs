use url::{Host, Url};

const WEB_SCHEMES: [&str; 2] = ["http", "https"];

pub(crate) fn of(website: &str) -> Option<String> {
    let website = website.trim();
    let url = match Url::parse(website) {
        Ok(url) if !url.scheme().contains('.') => url,
        _ => Url::parse(&format!("https://{website}")).ok()?,
    };
    if !WEB_SCHEMES.contains(&url.scheme()) {
        return None;
    }

    match url.host()? {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.');
            domain.contains('.').then(|| domain.to_owned())
        }
        Host::Ipv4(_) | Host::Ipv6(_) => None,
    }
}
