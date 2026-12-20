use futures_util::{StreamExt, TryStreamExt, stream};
use music_core::Result;
use music_stream::{Fetcher, Plan, Spool, answer_bytes};

const AGENT: &str = "Mozilla/5.0";
const AHEAD: usize = 3;
const RESUMES: u32 = 2;
const MEASURED_AT_ONCE: usize = 32;
const SEGMENT: &str = "$SEGMENT$";

pub(crate) struct Cdn {
    fetcher: Fetcher,
}

impl Cdn {
    pub(crate) fn new() -> Cdn {
        Cdn {
            fetcher: Fetcher::new(AGENT).ahead(AHEAD).tries(1 + RESUMES),
        }
    }

    pub(crate) async fn init(&self, template: &str) -> Result<Vec<u8>> {
        let request = self.fetcher.client().get(address(template, 0));
        Ok(answer_bytes(request).await?.to_vec())
    }

    pub(crate) async fn measure(&self, template: &str, count: usize) -> Result<Vec<u64>> {
        stream::iter(1..=count)
            .map(|index| async move { self.fetcher.length(&address(template, index)).await })
            .buffered(MEASURED_AT_ONCE)
            .try_collect()
            .await
    }

    pub(crate) async fn segments(
        &self,
        head: Vec<u8>,
        template: &str,
        lengths: &[u64],
        spool: &mut Spool,
    ) -> Result<()> {
        let plan = lengths
            .iter()
            .enumerate()
            .fold(Plan::new().lead(head), |plan, (index, length)| {
                plan.piece(address(template, index + 1), Some(*length))
            });
        self.fetcher.fetch(plan, spool).await
    }
}

fn address(template: &str, index: usize) -> String {
    template.replace(SEGMENT, &index.to_string())
}
