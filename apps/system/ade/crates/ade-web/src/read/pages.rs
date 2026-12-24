use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_html::Article;
use rikka_net::{Bytes, Client, Url, header};

use super::kind::{Kind, Served};
use super::page::{Content, Page, brief};
use super::pdf::{PdfText, PdfTools, Printed};
use super::shelf::Shelf;
use super::shown::{Room, Shown};
use super::{address, barrier};
use crate::error::{Error, Result};
use crate::recent::Recent;

const ACCEPT: &str =
    "text/markdown, text/html;q=0.9, application/xhtml+xml;q=0.9, text/plain;q=0.8, */*;q=0.5";
const MOST_MEGABYTES: usize = 50;

#[derive(Debug)]
pub(crate) struct Pages {
    client: Client,
    pdf: PdfTools,
    recent: Recent<Asked, Arc<Page>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Asked {
    address: Url,
    folder: PathBuf,
    room: Room,
}

struct Fetched {
    address: Url,
    served: Served,
    body: Bytes,
}

struct Saved {
    address: Url,
    served: Served,
    body: Bytes,
    kind: Kind,
    original: PathBuf,
    shelf: Shelf,
}

impl Pages {
    pub(crate) fn new(client: Client, pdf: PdfTools) -> Pages {
        Pages {
            client,
            pdf,
            recent: Recent::new(),
        }
    }

    pub(crate) async fn read(&self, address: &str, folder: &Path, room: Room) -> Result<Arc<Page>> {
        let asked = Asked {
            address: address::parse(address)?,
            folder: folder.to_owned(),
            room,
        };
        if let Some(page) = self.recent.get(&asked).filter(|page| page.is_kept()) {
            return Ok(page);
        }
        let fetched = self.fetch(&asked.address).await?;
        let page = Arc::new(self.keep(&asked, fetched).await?);
        self.recent.keep(asked, Arc::clone(&page));
        Ok(page)
    }

    async fn fetch(&self, asked: &Url) -> Result<Fetched> {
        let failed = |error: rikka_net::Error| match error {
            rikka_net::Error::PrivateAddress(host) => Error::Private(host),
            rikka_net::Error::TooLarge { .. } => Error::TooLarge {
                address: asked.to_string(),
                limit: MOST_MEGABYTES,
            },
            source => Error::Fetch {
                address: asked.to_string(),
                source,
            },
        };
        let mut response = self
            .client
            .get(asked.clone())
            .header(header::ACCEPT, ACCEPT)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        let address = response.url().clone();
        if barrier::stands(&mut response).await {
            return Err(Error::Barred {
                address: address.into(),
                status,
            });
        }
        if !status.is_success() {
            return Err(Error::Status {
                address: address.into(),
                status,
            });
        }
        let served = Served::new(response.content_type());
        let body = response
            .bytes_limited(MOST_MEGABYTES << 20)
            .await
            .map_err(failed)?;
        Ok(Fetched {
            address,
            served,
            body,
        })
    }

    async fn keep(&self, asked: &Asked, fetched: Fetched) -> Result<Page> {
        let room = asked.room;
        let shelf = Shelf::new(&asked.folder);
        let saved = unblocked(move || fetched.save(shelf)).await?;
        let page = Page {
            address: saved.address.to_string(),
            redirected_from: (saved.address != asked.address).then(|| asked.address.to_string()),
            title: None,
            published: None,
            original: saved.original.clone(),
            content: Content::Picture,
        };
        match saved.kind {
            Kind::Picture(_) => Ok(page),
            Kind::Other(_) => Ok(Page {
                content: Content::Other {
                    media: saved.served.media().to_owned(),
                    bytes: saved.body.len(),
                },
                ..page
            }),
            Kind::Text(_) | Kind::Markdown => {
                unblocked(move || {
                    Ok(Page {
                        content: saved.into_content(room),
                        ..page
                    })
                })
                .await
            }
            Kind::Html => unblocked(move || saved.article(page, room)).await,
            Kind::Pdf => {
                let printed = self.pdf.print(&saved.original).await?;
                let renderer = self.pdf.renderer();
                unblocked(move || {
                    Ok(Page {
                        content: saved.paper(&printed, renderer, room)?,
                        ..page
                    })
                })
                .await
            }
        }
    }
}

impl Fetched {
    fn save(self, shelf: Shelf) -> Result<Saved> {
        let Fetched {
            address,
            served,
            body,
        } = self;
        shelf.prune();
        let kind = served.kind(&address, &body);
        let original = shelf.put(&address, extension(&kind), &body)?;
        Ok(Saved {
            address,
            served,
            body,
            kind,
            original,
            shelf,
        })
    }
}

impl Saved {
    fn text(&self) -> String {
        self.served.decode(&self.address, &self.body, &self.kind)
    }

    fn into_content(self, room: Room) -> Content {
        let text = self.text();
        Content::Text {
            path: self.original,
            shown: match self.kind {
                Kind::Markdown => Shown::markdown(text, room),
                _ => Shown::plain(text, room),
            },
            pages: None,
        }
    }

    fn article(self, page: Page, room: Room) -> Result<Page> {
        let article = Article::read(&self.text(), &self.address);
        let title = article.title().map(brief);
        let published = article.published().map(brief);
        let is_sparse = article.is_sparse();
        let markdown = article.into_markdown();
        let content = match is_sparse && markdown.len() <= room.start {
            true => Content::Scripted { text: markdown },
            false => Content::Text {
                path: self.shelf.put(&self.address, "md", markdown.as_bytes())?,
                shown: Shown::markdown(markdown, room),
                pages: None,
            },
        };
        Ok(Page {
            title,
            published,
            content,
            ..page
        })
    }

    fn paper(&self, printed: &Printed, renderer: PathBuf, room: Room) -> Result<Content> {
        let read = PdfText::new(printed);
        Ok(match read.is_scanned {
            true => Content::Scanned {
                pages: read.pages,
                renderer,
            },
            false => Content::Text {
                path: self.shelf.put(&self.address, "txt", read.text.as_bytes())?,
                shown: Shown::plain(read.text, room),
                pages: (!printed.is_cut).then_some(read.pages),
            },
        })
    }
}

impl Page {
    fn is_kept(&self) -> bool {
        self.original.exists()
            && match &self.content {
                Content::Text { path, .. } => path.exists(),
                Content::Scripted { .. }
                | Content::Scanned { .. }
                | Content::Picture
                | Content::Other { .. } => true,
            }
    }
}

async fn unblocked<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(io::Error::other)?
}

fn extension(kind: &Kind) -> &str {
    match kind {
        Kind::Html => "html",
        Kind::Markdown => "md",
        Kind::Pdf => "pdf",
        Kind::Picture(extension) => extension,
        Kind::Text(extension) | Kind::Other(extension) => extension,
    }
}
