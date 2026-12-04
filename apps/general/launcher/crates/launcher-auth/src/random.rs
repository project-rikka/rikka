use zeroize::Zeroizing;

use crate::error::{Error, Result};

pub(crate) fn bytes<const N: usize>() -> Result<Zeroizing<[u8; N]>> {
    let mut drawn = Zeroizing::new([0u8; N]);
    getrandom::fill(drawn.as_mut_slice()).map_err(Error::Random)?;
    Ok(drawn)
}

pub(crate) fn uuid() -> Result<String> {
    Ok(rikka_types::uuid::v4(*bytes::<16>()?))
}
