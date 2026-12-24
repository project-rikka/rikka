use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

use rikka_test_property::{Property, Source};
use rikka_types::{Point, Size};
use rustix::fs::{CWD, Mode, mkfifoat};

use crate::support::{Running, alone};

const PIECES: [&str; 40] = [
    "word",
    " ",
    "\r\n",
    "\n",
    "\r",
    "\t",
    "\x08",
    "日本語",
    "👩‍👩‍👧",
    "e\u{301}",
    "\u{5E9}\u{5DC}",
    "https://example.com/a",
    "\x1b[31m",
    "\x1b[48;5;200m",
    "\x1b[38:2::1:2:3m",
    "\x1b[7m",
    "\x1b[4:3m",
    "\x1b[0m",
    "\x1b[H",
    "\x1b[999;999H",
    "\x1b[5;70H",
    "\x1b[2J",
    "\x1b[K",
    "\x1b[1J",
    "\x1b[3L",
    "\x1b[2M",
    "\x1b[4@",
    "\x1b[3P",
    "\x1b[9X",
    "\x1b[3;8r",
    "\x1b[r",
    "\x1bM",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b[?6h",
    "\x1b[?6l",
    "\x1b[4h",
    "\x1b[4l",
    "\x1b]8;;http://a.b\x1b\\",
    "\x1bc",
];

#[derive(Debug)]
enum Step {
    Print(Vec<u8>),
    Resize(Size),
    Drag(Point, Point),
    Hover(Point),
}

fn printed(source: &mut Source) -> Vec<u8> {
    source
        .vec(1..=24, |source| match source.chance(0.9) {
            true => source.pick(&PIECES).as_bytes().to_vec(),
            false => source.bytes(0..=6),
        })
        .concat()
}

fn point(source: &mut Source) -> Point {
    Point::new(source.float(-5.0..=700.0), source.float(-5.0..=500.0))
}

fn step(source: &mut Source) -> Step {
    match source.below(6) {
        0..=2 => Step::Print(printed(source)),
        3 => Step::Resize(Size::new(
            source.float(1.0..=700.0),
            source.float(1.0..=500.0),
        )),
        4 => Step::Drag(point(source), point(source)),
        _ => Step::Hover(point(source)),
    }
}

#[test]
fn any_output_is_drawn_as_a_fresh_view_would() {
    let _alone = alone();
    let pipes = AtomicUsize::new(0);
    Property::new().cases(24).check(
        |source| source.vec(1..=6, step),
        |steps| {
            let pipe = pipes.fetch_add(1, Ordering::Relaxed);
            let pipe = std::env::temp_dir().join(format!("any-output-{pipe}"));
            mkfifoat(CWD, &pipe, Mode::RUSR | Mode::WUSR).expect("the pipe is made");
            let mut running =
                Running::start(&format!("stty raw -echo; exec cat {}", pipe.display()));
            let mut output = File::options()
                .write(true)
                .open(&pipe)
                .expect("the shell reads the pipe");
            for (at, step) in steps.into_iter().enumerate() {
                match step {
                    Step::Print(bytes) => {
                        running.resize(Size::new(640.0, 400.0));
                        output.write_all(&bytes).expect("the shell reads on");
                        let marker = format!("{at}DONE");
                        write!(output, "\x18\x1b[0m\x1b[?1049l\x1b[r\x1b[H\x1b[2K{marker}")
                            .expect("the shell reads on");
                        running.wait_shown(&marker);
                    }
                    Step::Resize(view) => running.resize(view),
                    Step::Drag(from, to) => {
                        running.drag(from, to, rikka_types::Modifiers::NONE);
                        let _ = running.session.selected_text();
                    }
                    Step::Hover(at) => running.hover(at),
                }
                running.settle();
                assert_eq!(running.rows(), running.fresh_rows());
            }
        },
    );
}
