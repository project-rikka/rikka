use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rikka_file_kind::{Media, probe};
use rikka_file_view::{FileView, Start};
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::{ImageSource, Job, JobResult, Rendering, Styled, TypedUi, View, Work, text};
use rikka_widgets::column;

const VIEW: Size = Size::new(400.0, 300.0);
const SQUARE: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>";

struct Window {
    ui: TypedUi<FileView>,
    scene: Scene,
}

impl Window {
    fn open(view: FileView) -> Window {
        let mut window = Window {
            ui: TypedUi::new(view, page, Theme::dark()),
            scene: Scene::new(),
        };
        window.ui.set_viewport(VIEW, 1.0);
        window.act(FileView::start);
        window
    }

    fn act(&mut self, act: impl Fn(&mut FileView) + 'static) {
        self.ui.start(move |view: &mut FileView| act(view));
        self.settle();
    }

    fn settle(&mut self) {
        loop {
            let jobs = self.ui.take_jobs();
            let mut worked = false;
            for job in jobs {
                if let Job::Start {
                    id,
                    work: Work::Blocking(work),
                    ..
                } = job
                {
                    worked = true;
                    self.ui.complete_job(JobResult {
                        job: id,
                        output: Some(work()),
                    });
                }
            }
            if !worked {
                break;
            }
        }
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(Instant::now()));
    }

    fn shows(&self, needle: &str) -> bool {
        self.ui.dump().contains(needle)
    }

    fn shows_file(&self, path: &Path, media: Media) -> bool {
        self.ui
            .shows_image(&ImageSource::file_at(path, media.stamp).key())
    }
}

fn page(view: &FileView) -> impl View {
    column! {
        view.stage();
        text(match view.detail() {
            Some(_) => "displayed",
            None => "missing",
        });
    }
    .fill()
}

fn picture(path: &Path, width: u32) -> Media {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&width.to_be_bytes());
    png.extend_from_slice(&5_u32.to_be_bytes());
    png.resize(png.len() + width as usize, 0);
    std::fs::write(path, png).expect("a picture to write");
    probe(path)
        .expect("a readable file")
        .expect("a known format")
}

#[test]
fn rewritten_picture_is_read_again() {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let path = folder.path().join("picture.png");
    let first = picture(&path, 7);
    let view = FileView::open(&path, first, Start::Paused).expect("a picture opens");
    let mut window = Window::open(view);
    assert!(window.shows_file(&path, first));

    let second = picture(&path, 9);
    let rewritten = path.clone();
    window.act(move |view| view.reload(&rewritten, second));
    assert!(window.shows_file(&path, second));
}

#[test]
fn drawing_follows_its_document() {
    let mut window = Window::open(FileView::drawing(Arc::from(SQUARE)));
    assert!(window.shows("displayed"));

    window.act(|view| view.redraw(Arc::from(&b"<svg"[..])));
    assert!(window.shows("missing"));

    window.act(|view| view.redraw(Arc::from(SQUARE)));
    assert!(window.shows("displayed"));
}

#[test]
fn text_is_left_to_the_host() {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let path = folder.path().join("notes.md");
    std::fs::write(&path, "# Notes").expect("a file to write");
    let media = probe(&path)
        .expect("a readable file")
        .expect("a known format");
    assert!(FileView::open(&path, media, Start::Paused).is_none());
}
