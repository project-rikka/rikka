use crate::client::MailClient;
use crate::error::Result;
use crate::filter::FILTERS;
use crate::filter::saved::Filter;
use crate::identifier::FilterId;

impl MailClient {
    pub async fn filters(&self) -> Result<Vec<Filter>> {
        Ok(self
            .api()
            .get(FILTERS)
            .send_field_or_default("Filters")
            .await?)
    }

    pub async fn filter(&self, id: &FilterId) -> Result<Filter> {
        let response: Filter = self
            .api()
            .get(format!("{FILTERS}/{id}"))
            .send_field("Filter")
            .await?;
        Ok(response)
    }
}
