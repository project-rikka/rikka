use crate::allowance::window::Window;
use crate::error::Result;
use crate::transport::Transport;
use crate::wire::Reader;

#[derive(Clone, Debug)]
pub struct Meter {
    transport: Transport,
    read: Reader,
}

impl Meter {
    pub(crate) fn new(transport: Transport, read: Reader) -> Meter {
        Meter { transport, read }
    }

    pub async fn windows(&self) -> Result<Vec<Window>> {
        let published = self.transport.get().await?;
        Ok((self.read)(&published))
    }
}
