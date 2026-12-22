use std::ops::RangeInclusive;
use std::path::PathBuf;

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Boundary, Column, Point};

use crate::words::{self, REACH_LINES};

const FILE: &str = "file://";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) cells: RangeInclusive<Point>,
    pub(crate) uri: String,
    pub(crate) declared: bool,
    target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Page(rikka_open::Link),
    File(PathBuf),
}

impl Target {
    fn parse(uri: &str) -> Option<Target> {
        match uri.get(..FILE.len()) {
            Some(scheme) if scheme.eq_ignore_ascii_case(FILE) => {
                local_path(&uri[FILE.len()..]).map(Target::File)
            }
            _ => rikka_open::Link::parse(uri).ok().map(Target::Page),
        }
    }
}

impl Link {
    pub(crate) fn at<T>(term: &Term<T>, point: Point) -> Option<Link> {
        declared(term, point).or_else(|| detected(term, point))
    }

    pub(crate) fn open(&self) {
        let opened = match &self.target {
            Target::Page(link) => link.open(),
            Target::File(path) => rikka_open::open(&rikka_open::path_to_uri(path)),
        };
        if let Err(error) = opened {
            tracing::warn!("failed to open link: {error}");
        }
    }
}

fn declared<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let hyperlink = term.grid()[point].hyperlink()?;
    let target = Target::parse(hyperlink.uri())?;
    let shared = |at: Point| term.grid()[at].hyperlink().as_ref() == Some(&hyperlink);
    let first = Point::new(term.topmost_line().max(point.line - REACH_LINES), Column(0));
    let last = Point::new(
        term.bottommost_line().min(point.line + REACH_LINES),
        term.last_column(),
    );

    let mut start = point;
    while start != first {
        let previous = start.sub(term, Boundary::Grid, 1);
        if !shared(previous) {
            break;
        }
        start = previous;
    }
    let mut end = point;
    while end != last {
        let next = end.add(term, Boundary::Grid, 1);
        if !shared(next) {
            break;
        }
        end = next;
    }
    Some(Link {
        cells: start..=end,
        uri: hyperlink.uri().to_owned(),
        declared: true,
        target,
    })
}

fn detected<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let (cells, uri) = words::url_at(term, point)?;
    Some(Link {
        cells,
        target: Target::parse(&uri)?,
        uri,
        declared: false,
    })
}

fn local_path(place: &str) -> Option<PathBuf> {
    let (host, path) = place.split_once('/')?;
    let system = rustix::system::uname();
    let here = host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || system
            .nodename()
            .to_str()
            .is_ok_and(|name| name.eq_ignore_ascii_case(host));
    here.then(|| rikka_open::uri_to_path(&format!("{FILE}/{path}")))
        .flatten()
}
