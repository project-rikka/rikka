use std::path::Path;
use std::sync::Arc;

use twitter_core::{Account, Cookies, Error, Result, User, account_secret, chat_secret};

use crate::client::Client;
use crate::runtime::run;
use crate::session::Session;

pub const SIGN_IN_URL: &str = "https://x.com/i/flow/login";
pub const COOKIE_SITE: &str = "https://x.com";
const SECRET_LABEL: &str = "X session";

#[derive(Clone, Debug)]
pub struct Link {
    pub account: Account,
    pub user: Arc<User>,
    pub client: Client,
}

pub async fn resume(folder: &Path, language: &str) -> Result<Option<Link>> {
    let secret = account_secret(folder);
    let cookies: Option<Cookies> = {
        let secret = secret.clone();
        run(async move { secret.kept().await.map_err(|_| Error::Locked) }).await?
    };
    let Some(cookies) = cookies.filter(Cookies::is_signed_in) else {
        return Ok(None);
    };
    match connect(cookies, folder, language).await {
        Ok(link) => Ok(Some(link)),
        Err(Error::SignedOut(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn adopt(folder: &Path, cookies: Cookies, language: &str) -> Result<Link> {
    if !cookies.is_signed_in() {
        return Err(Error::SignedOut(
            "the sign-in page did not finish".to_owned(),
        ));
    }
    let secret = account_secret(folder);
    let link = connect(cookies, folder, language).await?;
    let kept = link.client.cookies();
    run(async move {
        secret
            .keep(SECRET_LABEL, &kept)
            .await
            .map_err(|error| Error::Storage(error.to_string()))
    })
    .await?;
    Ok(link)
}

async fn connect(cookies: Cookies, folder: &Path, language: &str) -> Result<Link> {
    let me = cookies
        .user_id()
        .ok_or_else(|| Error::SignedOut("the session names no account".to_owned()))?;
    let session = Session::new(cookies, Some(account_secret(folder)), language)?;
    let client = Client::new(session, me, Some(chat_secret(folder)));
    let user = client.myself().await?;
    Ok(Link {
        account: Account {
            id: user.id,
            handle: user.handle.clone(),
            name: user.name.clone(),
            avatar: user.avatar.as_ref().map(|avatar| avatar.url().to_owned()),
        },
        user,
        client,
    })
}
