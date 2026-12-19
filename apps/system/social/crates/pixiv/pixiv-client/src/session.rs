use std::time::Duration;

use jiff::ZonedDateTime;
use pixiv_api::oauth::{self, ClientHash};
use pixiv_api::{Error, Method, Request, Result, parse};
use rikka_account_book::FolderSecret;
use rikka_net::{Bytes, header};
use rikka_oauth::{Refresh, RefreshingToken, Token};
use serde_json::Value;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const PICTURE_TIMEOUT: Duration = Duration::from_secs(120);
const PICTURE_REFERER: &str = "https://app-api.pixiv.net/";
const SECRET_LABEL: &str = "pixiv sign-in";
const MOST_PICTURE: usize = 512 * 1024 * 1024;

#[derive(Clone)]
pub(crate) struct Tokens {
    oauth: rikka_oauth::Client,
    token: Token,
}

impl PartialEq for Tokens {
    fn eq(&self, other: &Tokens) -> bool {
        self.token.access_token() == other.token.access_token()
    }
}

impl Tokens {
    pub(crate) fn new(token: Token) -> Result<Tokens> {
        Ok(Tokens {
            oauth: oauth_client()?,
            token,
        })
    }

    pub(crate) fn token(&self) -> &Token {
        &self.token
    }
}

impl Refresh for Tokens {
    type Error = Error;

    fn expires_at(&self) -> Option<u64> {
        self.token.expires_at()
    }

    async fn refresh(&self) -> Result<Tokens> {
        let Some(refresh_token) = self.token.refresh_token() else {
            return Err(Error::SignedOut(
                "the sign-in holds no refresh token".to_owned(),
            ));
        };
        let mut grant = self
            .oauth
            .refresh(refresh_token)
            .field("include_policy", "true");
        for (name, value) in ClientHash::at(&ZonedDateTime::now()).headers() {
            grant = grant.header(name, value);
        }
        let token = grant.send().await.map_err(oauth_failure)?;
        Ok(Tokens {
            oauth: self.oauth.clone(),
            token: token.fill_missing_from(&self.token),
        })
    }
}

pub(crate) fn oauth_client() -> Result<rikka_oauth::Client> {
    rikka_oauth::Client::builder(oauth::CLIENT_ID, oauth::TOKEN_URL)
        .secret(oauth::CLIENT_SECRET)
        .header(header::USER_AGENT, oauth::SIGN_IN_USER_AGENT)
        .header("app-os", "android")
        .header("app-os-version", "11")
        .build()
        .map_err(Error::unreachable)
}

pub(crate) fn oauth_failure(error: rikka_oauth::Error) -> Error {
    match error {
        rikka_oauth::Error::ServerResponse(response) => {
            let status = response.status().as_u16();
            let message = parse::oauth_reason(response.body())
                .map_or_else(|| response.to_string(), str::to_owned);
            match status {
                400 | 401 => Error::SignedOut(message),
                _ => Error::Refused { status, message },
            }
        }
        rikka_oauth::Error::Http(error) => Error::unreachable(error),
        error => Error::Refused {
            status: 0,
            message: error.to_string(),
        },
    }
}

pub(crate) async fn keep(secret: &FolderSecret, token: &Token) -> Result<()> {
    secret
        .keep(SECRET_LABEL, token)
        .await
        .map_err(|error| Error::Storage(error.to_string()))
}

pub(crate) struct Session {
    http: rikka_net::Client,
    tokens: RefreshingToken<Tokens>,
    language: String,
}

enum Attempt {
    Done(String),
    Rejected,
}

impl Session {
    pub(crate) fn new(tokens: Tokens, secret: FolderSecret, language: &str) -> Result<Session> {
        let http = rikka_net::Client::builder()
            .user_agent(oauth::API_USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(Error::unreachable)?;
        let tokens = RefreshingToken::new(tokens).on_refresh(move |renewed: &Tokens| {
            let secret = secret.clone();
            let token = renewed.token.clone();
            crate::runtime::handle().spawn(async move {
                if let Err(error) = secret.renew(SECRET_LABEL, &token).await {
                    tracing::warn!("failed to keep the renewed pixiv sign-in: {error}");
                }
            });
        });
        Ok(Session {
            http,
            tokens,
            language: language.to_owned(),
        })
    }

    pub(crate) async fn json(&self, request: &Request) -> Result<Value> {
        let body = self.text(request).await?;
        serde_json::from_str(&body).map_err(Error::unreadable)
    }

    pub(crate) async fn text(&self, request: &Request) -> Result<String> {
        let tokens = self.tokens.current().await?;
        if let Attempt::Done(body) = self.attempt(request, &tokens).await? {
            return Ok(body);
        }
        let renewed = self.tokens.renew(&tokens).await?;
        match self.attempt(request, &renewed).await? {
            Attempt::Done(body) => Ok(body),
            Attempt::Rejected => Err(Error::SignedOut(
                "pixiv refused the renewed sign-in".to_owned(),
            )),
        }
    }

    async fn attempt(&self, request: &Request, tokens: &Tokens) -> Result<Attempt> {
        let mut builder = match request.method {
            Method::Get => self.http.get(request.url.as_str()),
            Method::Post => self.http.post(request.url.as_str()).form(&request.form),
        };
        for (name, value) in oauth::api_headers(&ZonedDateTime::now(), &self.language) {
            builder = builder.header(name, value);
        }
        let response = builder
            .bearer_auth(tokens.token.access_token())
            .send()
            .await
            .map_err(Error::unreachable)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(Error::unreachable)?;
        if (200..300).contains(&status) {
            return Ok(Attempt::Done(body));
        }
        if parse::is_token_rejected(status, &body) {
            return Ok(Attempt::Rejected);
        }
        Err(parse::failure(status, &body))
    }

    pub(crate) async fn picture(&self, url: &str) -> Result<Bytes> {
        let response = self
            .http
            .get(url)
            .header(header::REFERER, PICTURE_REFERER)
            .timeout(PICTURE_TIMEOUT)
            .send()
            .await
            .map_err(Error::unreachable)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(parse::failure(status, ""));
        }
        response
            .bytes_limited(MOST_PICTURE)
            .await
            .map_err(Error::unreachable)
    }
}
