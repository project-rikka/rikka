use http::{HeaderName, HeaderValue, header};

use crate::error::{Error, Result};

const SECRET: [HeaderName; 3] = [
    header::AUTHORIZATION,
    header::PROXY_AUTHORIZATION,
    header::COOKIE,
];

pub(crate) fn pair<K, V>(name: K, value: V) -> Result<(HeaderName, HeaderValue)>
where
    K: TryInto<HeaderName>,
    V: TryInto<HeaderValue>,
{
    let name = name
        .try_into()
        .map_err(|_| Error::InvalidHeader("invalid header name".to_owned()))?;
    let mut value: HeaderValue = value
        .try_into()
        .map_err(|_| Error::InvalidHeader("invalid header value".to_owned()))?;
    if SECRET.contains(&name) {
        value.set_sensitive(true);
    }

    Ok((name, value))
}
