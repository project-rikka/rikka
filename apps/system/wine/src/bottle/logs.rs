use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::row;

use crate::load::{Load, loading};
use crate::wine::Wine;

const TAIL: u64 = 512 * 1024;

#[derive(Default)]
pub(crate) struct Logs {
    files: Load<Vec<PathBuf>>,
    shown: usize,
    lines: Load<Rc<[String]>>,
}

fn read_tail(path: &Path) -> std::io::Result<Vec<String>> {
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let start = length.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    Ok(lines)
}

impl Wine {
    pub(super) fn load_log_files(&mut self) {
        let Some(folder) = self.selected_bottle().map(|bottle| bottle.logs()) else {
            return;
        };
        self.bottle.logs.files = Load::Loading;
        spawn_blocking(
            move || wine_launch::logs(&folder),
            |wine: &mut Wine, files: Vec<PathBuf>| {
                wine.bottle.logs.files = Load::Ready(files);
                wine.bottle.logs.shown = 0;
                wine.load_log();
            },
        );
    }

    fn show_log(&mut self, at: usize) {
        self.bottle.logs.shown = at;
        self.load_log();
    }

    fn load_log(&mut self) {
        let Some(path) = self
            .bottle
            .logs
            .files
            .ready()
            .and_then(|files| files.get(self.bottle.logs.shown))
            .cloned()
        else {
            self.bottle.logs.lines = Load::Ready(Rc::from(Vec::new()));
            return;
        };
        self.bottle.logs.lines = Load::Loading;
        spawn_blocking(
            move || read_tail(&path).map_err(|error| error.to_string()),
            |wine: &mut Wine, read: Result<Vec<String>, String>| {
                wine.bottle.logs.lines = match read {
                    Ok(lines) => Load::Ready(Rc::from(lines)),
                    Err(error) => Load::Failed(error),
                };
            },
        );
    }

    fn open_logs_folder(&mut self) {
        let Some(folder) = self.selected_bottle().map(|bottle| bottle.logs()) else {
            return;
        };
        if let Err(error) = rikka_open::open(&folder.display().to_string()) {
            self.fail(error.to_string());
        }
    }
}

pub(super) fn view(wine: &Wine) -> Element {
    let logs = &wine.bottle.logs;
    let names: Vec<String> = logs
        .files
        .ready()
        .map(|files| {
            files
                .iter()
                .filter_map(|path| {
                    path.file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    let toolbar = row! {
        combo((!names.is_empty()).then_some(logs.shown))
            .options(names)
            .placeholder(tr!("wine.logs.none"))
            .on_select(Wine::show_log)
            .width(Length::px(360.0));
        spacer().grow(1.0);
        button(labelled(MaterialSymbol::REFRESH, tr!("wine.logs.refresh")))
            .ghost()
            .on_press(Wine::load_log_files);
        button(labelled(MaterialSymbol::FOLDER_OPEN, tr!("wine.logs.folder")))
            .ghost()
            .on_press(Wine::open_logs_folder);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::WIDE, Space::NONE))
    .fill_width();
    let body = loading(&logs.lines, |lines: &Rc<[String]>| {
        let lines = Rc::clone(lines);
        match lines.is_empty() {
            true => status_page(MaterialSymbol::RECEIPT_LONG, tr!("wine.logs.empty"))
                .compact()
                .fill()
                .any(),
            false => lazy_column(lines.len(), move |slot| {
                container(
                    text(lines[slot.index].clone())
                        .caption()
                        .tabular()
                        .no_wrap(),
                )
                .padding(Inset::xy(Space::NORMAL, Space::HAIR))
                .any()
            })
            .fill()
            .any(),
        }
    });
    rikka_widgets::column! {
        toolbar;
        container(container(body).surface().radius(Corner::Panel).border(1.0, palette().outline).clip_content().fill())
            .padding(Inset::edges(Space::NONE, Space::WIDE, Space::WIDE, Space::WIDE))
            .grow(1.0)
            .fill_width();
    }
    .gap(Space::NORMAL)
    .fill()
    .any()
}
