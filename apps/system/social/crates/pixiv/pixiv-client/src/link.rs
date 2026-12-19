use std::path::Path;
use std::sync::Arc;

use jiff::ZonedDateTime;
use pixiv_api::oauth::{self, ClientHash};
use pixiv_api::{Error, Me, Result, parse};
use rikka_account_book::{FolderSecret, Vault};
use rikka_oauth::{Pkce, Refresh, Token};
use rikka_secrets::schema;

use crate::client::Client;
use crate::runtime::run;
use crate::session::{Session, Tokens, keep, oauth_client, oauth_failure};

pub const VAULT: Vault = Vault::new(schema::PIXIV);
const TOKEN_SECRET: &str = "oauth";

#[must_use]
pub fn token_secret(folder: &Path) -> FolderSecret {
    VAULT.secret(folder).kind(TOKEN_SECRET)
}

#[derive(Clone, Debug)]
pub struct Link {
    pub me: Arc<Me>,
    pub client: Client,
}

pub struct SignIn {
    pkce: Pkce,
}

impl SignIn {
    #[must_use]
    pub fn new() -> SignIn {
        SignIn { pkce: Pkce::new() }
    }

    #[must_use]
    pub fn url(&self) -> String {
        oauth::login_url(self.pkce.challenge())
    }
}

impl Default for SignIn {
    fn default() -> SignIn {
        SignIn::new()
    }
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("SignIn").finish_non_exhaustive()
    }
}

pub async fn resume(folder: &Path, language: &str) -> Result<Option<Link>> {
    let secret = token_secret(folder);
    let kept: Option<Token> = {
        let secret = secret.clone();
        run(async move { secret.kept().await.map_err(|_| Error::Locked) }).await?
    };
    let Some(token) = kept else {
        return Ok(None);
    };
    let kept_at = secret.clone();
    let renewed = run(async move {
        let tokens = Tokens::new(token)?.refresh().await?;
        keep(&kept_at, tokens.token()).await?;
        Ok(tokens)
    })
    .await;
    match renewed {
        Ok(tokens) => connect(tokens, secret, language).map(Some),
        Err(Error::SignedOut(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn adopt(folder: &Path, code: String, sign_in: SignIn, language: &str) -> Result<Link> {
    let secret = token_secret(folder);
    let kept_at = secret.clone();
    let token = run(async move {
        let oauth = oauth_client()?;
        let mut grant = oauth
            .exchange_code(&code, oauth::CALLBACK_URL, Some(&sign_in.pkce))
            .field("include_policy", "true");
        for (name, value) in ClientHash::at(&ZonedDateTime::now()).headers() {
            grant = grant.header(name, value);
        }
        let token = grant.send().await.map_err(oauth_failure)?;
        keep(&kept_at, &token).await?;
        Ok(token)
    })
    .await?;
    connect(Tokens::new(token)?, secret, language)
}

fn connect(tokens: Tokens, secret: FolderSecret, language: &str) -> Result<Link> {
    let me = Arc::new(parse::me(tokens.token().body())?);
    let session = Session::new(tokens, secret, language)?;
    Ok(Link {
        client: Client::new(session, me.id),
        me,
    })
}
