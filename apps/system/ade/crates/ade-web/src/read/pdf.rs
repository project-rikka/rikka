use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use rikka_shipped::Shipped;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::error::{Error, Result};

const SHIPPED: Shipped = Shipped {
    variable: "RIKKA_POPPLER_PATH",
    installed: "lib/rikka-poppler",
};
const EXTRACTOR: &str = "pdftotext";
const RENDERER: &str = "pdftoppm";
const PAGE_END: char = '\u{c}';
const DEADLINE: Duration = Duration::from_secs(60);
const MOST_TEXT: u64 = 32 * 1024 * 1024;
const MOST_COMPLAINTS: u64 = 64 * 1024;
const CUT: &str = "\n--- the rest of the text was too long to keep ---\n";
const LEAST_PER_PAGE: usize = 16;

#[derive(Debug)]
pub(crate) struct PdfTools {
    folder: Option<PathBuf>,
}

pub(super) struct Printed {
    text: Vec<u8>,
    pub(super) is_cut: bool,
}

pub(super) struct PdfText {
    pub(super) text: String,
    pub(super) pages: usize,
    pub(super) is_scanned: bool,
}

impl PdfTools {
    pub(crate) fn new(folder: Option<PathBuf>) -> PdfTools {
        PdfTools { folder }
    }

    pub(super) fn renderer(&self) -> PathBuf {
        self.program(RENDERER)
    }

    pub(super) async fn print(&self, pdf: &Path) -> Result<Printed> {
        match tokio::time::timeout(DEADLINE, self.extract(pdf)).await {
            Ok(extracted) => extracted,
            Err(_) => Err(Error::Pdf(format!(
                "it took over {} seconds",
                DEADLINE.as_secs()
            ))),
        }
    }

    async fn extract(&self, pdf: &Path) -> Result<Printed> {
        let unusable = |error: io::Error| Error::Pdf(format!("{EXTRACTOR}: {error}"));
        let mut running = Command::new(self.program(EXTRACTOR))
            .args(["-enc", "UTF-8", "-eol", "unix"])
            .arg(pdf)
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(unusable)?;
        let (Some(output), Some(mut complaints)) = (running.stdout.take(), running.stderr.take())
        else {
            unreachable!("both pipes were asked for");
        };
        let printing = async move {
            let mut text = Vec::new();
            output.take(MOST_TEXT).read_to_end(&mut text).await?;
            Ok::<_, io::Error>(text)
        };
        let complaining = async move {
            let mut complained = Vec::new();
            (&mut complaints)
                .take(MOST_COMPLAINTS)
                .read_to_end(&mut complained)
                .await?;
            tokio::io::copy(&mut complaints, &mut tokio::io::sink()).await?;
            Ok(complained)
        };
        let (text, complained) = tokio::try_join!(printing, complaining).map_err(unusable)?;
        let status = running.wait().await.map_err(unusable)?;
        if text.is_empty() && !status.success() {
            let complained = String::from_utf8_lossy(&complained);
            let reason = complained.lines().next().unwrap_or("no text came out");
            return Err(Error::Pdf(reason.to_owned()));
        }
        Ok(Printed {
            is_cut: text.len() as u64 == MOST_TEXT,
            text,
        })
    }

    fn program(&self, name: &str) -> PathBuf {
        match &self.folder {
            Some(folder) => folder.join(name),
            None => SHIPPED.find(name).unwrap_or_else(|| name.into()),
        }
    }
}

impl PdfText {
    pub(super) fn new(printed: &Printed) -> PdfText {
        let text = String::from_utf8_lossy(&printed.text);
        let pages: Vec<&str> = text
            .strip_suffix(PAGE_END)
            .unwrap_or(&text)
            .split(PAGE_END)
            .collect();
        let letters = text
            .chars()
            .filter(|character| character.is_alphanumeric())
            .count();
        let mut paged = pages
            .iter()
            .enumerate()
            .map(|(index, page)| format!("--- page {} ---\n\n{}\n", index + 1, page.trim()))
            .collect::<Vec<_>>()
            .join("\n");
        if printed.is_cut {
            paged.push_str(CUT);
        }
        PdfText {
            text: paged,
            pages: pages.len(),
            is_scanned: letters < LEAST_PER_PAGE * pages.len(),
        }
    }
}
