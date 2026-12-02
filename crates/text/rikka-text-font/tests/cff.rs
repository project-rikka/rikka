use rikka_text_font::{Font, FontFile, GlyphId, Location, OutlineScratch, OutlineSink, Tag};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Default)]
struct Path(Vec<Command>);

impl OutlineSink for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::Move(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::Line(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.push(Command::Quad(x1, y1, x, y));
    }

    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.push(Command::Cubic(x1, y1, x2, y2, x, y));
    }

    fn close(&mut self) {
        self.0.push(Command::Close);
    }
}

impl Path {
    fn points(&self) -> Vec<(f32, f32)> {
        self.0
            .iter()
            .flat_map(|command| match *command {
                Command::Move(x, y) | Command::Line(x, y) => vec![(x, y)],
                Command::Quad(a, b, x, y) => vec![(a, b), (x, y)],
                Command::Cubic(a, b, c, d, x, y) => vec![(a, b), (c, d), (x, y)],
                Command::Close => vec![],
            })
            .collect()
    }

    fn bounds(&self) -> Option<[f32; 4]> {
        let points = self.points();
        let first = points.first()?;
        Some(
            points
                .iter()
                .fold([first.0, first.1, first.0, first.1], |b, &(x, y)| {
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                }),
        )
    }

    fn contours(&self) -> usize {
        self.0
            .iter()
            .filter(|command| matches!(command, Command::Move(..)))
            .count()
    }

    fn tight_bounds(&self) -> Option<[f32; 4]> {
        let mut points = Vec::new();
        let mut current = (0.0, 0.0);
        for command in &self.0 {
            match *command {
                Command::Move(x, y) | Command::Line(x, y) | Command::Quad(_, _, x, y) => {
                    current = (x, y)
                }
                Command::Cubic(a, b, c, d, x, y) => {
                    for step in 1..16 {
                        let t = step as f32 / 16.0;
                        let u = 1.0 - t;
                        points.push((
                            u * u * u * current.0
                                + 3.0 * u * u * t * a
                                + 3.0 * u * t * t * c
                                + t * t * t * x,
                            u * u * u * current.1
                                + 3.0 * u * u * t * b
                                + 3.0 * u * t * t * d
                                + t * t * t * y,
                        ));
                    }
                    current = (x, y);
                }
                Command::Close => continue,
            }
            points.push(current);
        }
        let first = *points.first()?;
        Some(
            points
                .iter()
                .fold([first.0, first.1, first.0, first.1], |b, &(x, y)| {
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                }),
        )
    }

    fn area(&self) -> f32 {
        let mut area = 0.0;
        let mut current = (0.0, 0.0);
        let mut start = (0.0, 0.0);
        let mut edge = |from: (f32, f32), to: (f32, f32)| area += from.0 * to.1 - to.0 * from.1;
        for command in &self.0 {
            match *command {
                Command::Move(x, y) => {
                    start = (x, y);
                    current = start;
                }
                Command::Line(x, y) => {
                    edge(current, (x, y));
                    current = (x, y);
                }
                Command::Quad(_, _, x, y) => {
                    edge(current, (x, y));
                    current = (x, y);
                }
                Command::Cubic(a, b, c, d, x, y) => {
                    let from = current;
                    for step in 1..=8 {
                        let t = step as f32 / 8.0;
                        let u = 1.0 - t;
                        let point = (
                            u * u * u * from.0
                                + 3.0 * u * u * t * a
                                + 3.0 * u * t * t * c
                                + t * t * t * x,
                            u * u * u * from.1
                                + 3.0 * u * u * t * b
                                + 3.0 * u * t * t * d
                                + t * t * t * y,
                        );
                        edge(current, point);
                        current = point;
                    }
                }
                Command::Close => {
                    edge(current, start);
                    current = start;
                }
            }
        }
        area.abs() / 2.0
    }
}

fn outline(font: &Font<'_>, glyph: u16, location: &Location) -> Option<Path> {
    let mut path = Path::default();
    font.outline(
        GlyphId(glyph),
        location,
        &mut OutlineScratch::default(),
        &mut path,
    )
    .ok()?;
    Some(path)
}

fn u16_at(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

fn i16_at(data: &[u8], offset: usize) -> i16 {
    u16_at(data, offset) as i16
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn glyf_bounds(font: &Font<'_>, glyph: u16) -> Option<[f32; 4]> {
    let head = font.table(Tag::new(b"head")).unwrap();
    let loca = font.table(Tag::new(b"loca")).unwrap();
    let glyf = font.table(Tag::new(b"glyf")).unwrap();
    let (start, end) = if i16_at(head, 50) == 0 {
        let at = usize::from(glyph) * 2;
        (
            usize::from(u16_at(loca, at)) * 2,
            usize::from(u16_at(loca, at + 2)) * 2,
        )
    } else {
        let at = usize::from(glyph) * 4;
        (u32_at(loca, at) as usize, u32_at(loca, at + 4) as usize)
    };
    (end > start).then(|| [2, 4, 6, 8].map(|offset| f32::from(i16_at(glyf, start + offset))))
}

#[test]
fn cff_outlines_match_truetype_build() {
    let otf = rikka_test_fonts::font_bytes("JetBrainsMono-Regular.otf");
    let ttf = rikka_test_fonts::font_bytes("JetBrainsMono-Regular.ttf");
    let otf = Font::new(&otf).unwrap();
    let ttf = Font::new(&ttf).unwrap();
    assert_eq!(otf.glyph_count(), ttf.glyph_count());
    let mut compared = 0;
    for glyph in 0..otf.glyph_count() {
        let path = outline(&otf, glyph, &Location::default()).unwrap();
        match (path.tight_bounds(), glyf_bounds(&ttf, glyph)) {
            (Some(cubic), Some(quadratic)) => {
                for (a, b) in cubic.iter().zip(quadratic) {
                    assert!(
                        (a - b).abs() <= 24.0,
                        "glyph {glyph}: {cubic:?} vs {quadratic:?}"
                    );
                }
                compared += 1;
            }
            (None, None) => {}
            (cubic, quadratic) => panic!("glyph {glyph}: {cubic:?} vs {quadratic:?}"),
        }
    }
    assert!(compared > 1000);
}

#[test]
fn cff2_outlines_follow_weight_axis() {
    let data = rikka_test_fonts::font_bytes("NotoSansCJK-VF.otf.ttc");
    let file = FontFile::new(&data).unwrap();
    let font = file.face(0).unwrap();
    assert!(font.cff().is_none());
    let head = font.table(Tag::new(b"head")).unwrap();
    let font_box = [36, 38, 40, 42].map(|offset| f32::from(i16_at(head, offset)));
    let axis = font.fvar().unwrap().axis(0).unwrap();
    assert_eq!(
        (axis.tag, axis.min, axis.max),
        (Tag::new(b"wght"), 100.0, 900.0)
    );
    let thin = font.location([(Tag::new(b"wght"), 100.0)]);
    let medium = font.location([(Tag::new(b"wght"), 500.0)]);
    let black = font.location([(Tag::new(b"wght"), 900.0)]);
    assert_ne!(thin, black);
    let mut heavier = 0;
    let mut compared = 0;
    for glyph in (1..font.glyph_count()).step_by(97) {
        let regular = outline(&font, glyph, &medium).unwrap();
        let light = outline(&font, glyph, &thin).unwrap();
        let bold = outline(&font, glyph, &black).unwrap();
        for path in [&regular, &light, &bold] {
            if let Some(bounds) = path.bounds() {
                assert!(
                    bounds[0] >= font_box[0] && bounds[1] >= font_box[1],
                    "glyph {glyph}"
                );
                assert!(
                    bounds[2] <= font_box[2] && bounds[3] <= font_box[3],
                    "glyph {glyph}"
                );
            }
        }
        if regular.0.is_empty() {
            continue;
        }
        compared += 1;
        assert_eq!(light.contours(), bold.contours());
        if bold.area() > regular.area() && regular.area() > light.area() {
            heavier += 1;
        }
    }
    assert!(compared > 500);
    assert!(heavier * 10 >= compared * 9, "{heavier} of {compared}");
}
