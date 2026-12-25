//! The invoice and the receipt: PDFs made when they are asked for and never stored. A document is described by a
//! [`Sheet`], laid out into pages that hold lines of text, and drawn with `krilla`. Long names wrap, a long list of
//! guests runs on to a second page with its heading repeated, and the totals are never split across two pages.

pub mod fonts;
pub mod sheets;

use std::sync::Arc;

use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use krilla::{Document, SerializeSettings};

use self::fonts::Metrics;

const WIDTH: f32 = 595.28;
const HEIGHT: f32 = 841.89;
const MARGIN: f32 = 48.0;
const BODY: f32 = 10.0;
const LEADING: f32 = 14.0;
/// The lowest a line of the body goes; the footer has the rest.
const BOTTOM: f32 = HEIGHT - 64.0;
const NAVY: (u8, u8, u8) = (0x14, 0x23, 0x3d);
const GREY: (u8, u8, u8) = (0x6b, 0x72, 0x80);
const RULE: (u8, u8, u8) = (0xd1, 0xd5, 0xdb);

/// What a document says, before it is laid out.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub title: String,
    pub number: String,
    pub date: String,
    pub agency_name: String,
    /// The lines under the agency's name: address, phone and email.
    pub agency_lines: Vec<String>,
    /// Two blocks side by side under the heading: who it is for, and what it is for.
    pub left: Block,
    pub right: Block,
    /// The heading of the table and its rows, as (what, amount).
    pub table_head: (String, String),
    pub table: Vec<(String, String)>,
    /// The totals under the table, kept together.
    pub totals: Vec<(String, String)>,
    /// Closing lines under the totals.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub heading: String,
    pub lines: Vec<String>,
}

/// How a PDF is written. Tests turn compression off so that the text in the file can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    On,
    Off,
}

/// A finished document: its bytes and what it needed.
pub struct Rendered {
    pub bytes: Vec<u8>,
    pub pages: usize,
    /// Whether a character had no glyph in Overpass, so that Noto Sans SC was read and embedded.
    pub used_noto: bool,
}

#[derive(Clone, Copy)]
enum Face {
    Regular,
    Bold,
}

/// One line of text at a place on a page, the baseline `y` points from the top.
struct Text {
    x: f32,
    y: f32,
    size: f32,
    face: Face,
    color: (u8, u8, u8),
    text: String,
}

struct Bar {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: (u8, u8, u8),
}

#[derive(Default)]
struct Page {
    texts: Vec<Text>,
    bars: Vec<Bar>,
}

/// The metrics of the fonts, to choose one for each character and to wrap lines.
struct Ruler {
    regular: Metrics,
    bold: Metrics,
    noto: Option<Metrics>,
}

impl Ruler {
    fn width(&self, text: &str, size: f32, face: Face) -> f32 {
        text.chars()
            .map(|character| self.character(character, size, face))
            .sum()
    }

    fn character(&self, character: char, size: f32, face: Face) -> f32 {
        let latin = match face {
            Face::Regular => &self.regular,
            Face::Bold => &self.bold,
        };
        if latin.has(character) {
            latin.width(character, size)
        } else if let Some(noto) = self.noto.as_ref().filter(|noto| noto.has(character)) {
            noto.width(character, size)
        } else {
            latin.width(character, size)
        }
    }

    /// The lines that `text` makes in `width` points: at spaces, and inside a word that is longer than a line, which
    /// a name without spaces, in Chinese or too long, always is.
    fn wrap(&self, text: &str, width: f32, size: f32, face: Face) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            let mut taken = 0.0;
            for word in paragraph.split(' ') {
                let word_width = self.width(word, size, face);
                let space = if line.is_empty() {
                    0.0
                } else {
                    self.character(' ', size, face)
                };
                if !line.is_empty() && taken + space + word_width <= width {
                    line.push(' ');
                    line.push_str(word);
                    taken += space + word_width;
                } else if word_width <= width {
                    if !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                    }
                    line.push_str(word);
                    taken = word_width;
                } else {
                    // A word longer than a line breaks where it must.
                    if !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                    }
                    taken = 0.0;
                    for character in word.chars() {
                        let advance = self.character(character, size, face);
                        if taken + advance > width && !line.is_empty() {
                            lines.push(std::mem::take(&mut line));
                            taken = 0.0;
                        }
                        line.push(character);
                        taken += advance;
                    }
                }
            }
            lines.push(line);
        }

        lines
    }
}

/// Pages being filled from the top.
struct Flow<'a> {
    ruler: &'a Ruler,
    pages: Vec<Page>,
    y: f32,
}

impl<'a> Flow<'a> {
    fn new(ruler: &'a Ruler) -> Self {
        Self {
            ruler,
            pages: vec![Page::default()],
            y: MARGIN,
        }
    }

    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().expect("a page")
    }

    fn new_page(&mut self) {
        self.pages.push(Page::default());
        self.y = MARGIN;
    }

    fn text(&mut self, x: f32, y: f32, size: f32, face: Face, color: (u8, u8, u8), text: &str) {
        self.page().texts.push(Text {
            x,
            y,
            size,
            face,
            color,
            text: text.to_string(),
        });
    }

    fn right(&mut self, right: f32, y: f32, size: f32, face: Face, color: (u8, u8, u8), text: &str) {
        let x = right - self.ruler.width(text, size, face);
        self.text(x, y, size, face, color, text);
    }

    fn rule(&mut self, y: f32) {
        self.page().bars.push(Bar {
            x: MARGIN,
            y,
            width: WIDTH - 2.0 * MARGIN,
            height: 0.6,
            color: RULE,
        });
    }

    /// Writes wrapped lines from `x`, from the cursor, and returns the y after the last.
    fn paragraph(&mut self, x: f32, width: f32, size: f32, face: Face, color: (u8, u8, u8), text: &str) -> f32 {
        let mut y = self.y;
        for line in self.ruler.wrap(text, width, size, face) {
            y += size + 4.0;
            self.text(x, y, size, face, color, &line);
        }

        y
    }
}

/// Lays `sheet` out into pages.
fn lay_out(sheet: &Sheet, ruler: &Ruler) -> Vec<Page> {
    let mut flow = Flow::new(ruler);
    let content = WIDTH - 2.0 * MARGIN;
    let right_edge = WIDTH - MARGIN;
    let half = 250.0;

    // The heading: the agency on the left, the document on the right.
    let top = flow.y;
    flow.y = flow.paragraph(MARGIN, half, 16.0, Face::Bold, NAVY, &sheet.agency_name);
    for line in &sheet.agency_lines {
        flow.y = flow.paragraph(MARGIN, half, 9.0, Face::Regular, GREY, line);
    }
    let left_end = flow.y;
    flow.right(
        right_edge,
        top + 22.0,
        22.0,
        Face::Bold,
        NAVY,
        &sheet.title.to_uppercase(),
    );
    flow.right(right_edge, top + 42.0, 11.0, Face::Bold, NAVY, &sheet.number);
    flow.right(right_edge, top + 58.0, BODY, Face::Regular, GREY, &sheet.date);
    flow.y = left_end.max(top + 64.0) + 10.0;
    flow.rule(flow.y);
    flow.y += 14.0;

    // Who it is for and what it is for.
    let start = flow.y;
    let mut ends = Vec::new();
    for (block, x) in [(&sheet.left, MARGIN), (&sheet.right, MARGIN + half + 20.0)] {
        flow.y = start;
        flow.y = flow.paragraph(x, half, 8.5, Face::Bold, GREY, &block.heading.to_uppercase()) + 2.0;
        for line in &block.lines {
            flow.y = flow.paragraph(x, half, BODY, Face::Regular, NAVY, line);
        }
        ends.push(flow.y);
    }
    flow.y = ends.into_iter().fold(start, f32::max) + 14.0;

    // The table. Its heading comes back at the top of each page it runs on to.
    let amount_x = right_edge;
    let name_width = content - 90.0;
    let heading = |flow: &mut Flow<'_>| {
        let y = flow.y + 12.0;
        flow.text(MARGIN, y, 8.5, Face::Bold, GREY, &sheet.table_head.0.to_uppercase());
        flow.right(amount_x, y, 8.5, Face::Bold, GREY, &sheet.table_head.1.to_uppercase());
        flow.rule(y + 6.0);
        flow.y = y + 6.0;
    };
    heading(&mut flow);
    for (what, amount) in &sheet.table {
        let lines = ruler.wrap(what, name_width, BODY, Face::Regular);
        let height = lines.len() as f32 * LEADING + 8.0;
        if flow.y + height > BOTTOM {
            flow.new_page();
            heading(&mut flow);
        }
        let first = flow.y + 4.0 + BODY + 1.0;
        for (index, line) in lines.iter().enumerate() {
            flow.text(MARGIN, first + index as f32 * LEADING, BODY, Face::Regular, NAVY, line);
        }
        flow.right(amount_x, first, BODY, Face::Regular, NAVY, amount);
        flow.y += height;
        flow.rule(flow.y);
    }

    // The totals stay together: all of them on this page, or all of them on the next.
    let totals_height = sheet.totals.len() as f32 * 20.0 + 18.0;
    if flow.y + totals_height > BOTTOM {
        flow.new_page();
    }
    flow.y += 10.0;
    let box_x = MARGIN + content - 230.0;
    for (index, (label, amount)) in sheet.totals.iter().enumerate() {
        let last = index + 1 == sheet.totals.len();
        let face = if last { Face::Bold } else { Face::Regular };
        let y = flow.y + 14.0 + index as f32 * 20.0;
        flow.text(box_x, y, 11.0, face, NAVY, label);
        flow.right(right_edge, y, 11.0, face, NAVY, amount);
    }
    flow.y += totals_height;
    for note in &sheet.notes {
        if flow.y + LEADING * 2.0 > BOTTOM {
            flow.new_page();
        }
        flow.y = flow.paragraph(MARGIN, content, 9.0, Face::Regular, GREY, note) + 4.0;
    }

    // The footer of each page.
    let count = flow.pages.len();
    for (index, page) in flow.pages.iter_mut().enumerate() {
        let y = HEIGHT - 36.0;
        page.bars.push(Bar {
            x: MARGIN,
            y: y - 14.0,
            width: content,
            height: 0.6,
            color: RULE,
        });
        page.texts.push(Text {
            x: MARGIN,
            y,
            size: 8.5,
            face: Face::Regular,
            color: GREY,
            text: format!("{} - {}", sheet.agency_name, sheet.number),
        });
        let label = format!("Page {} of {count}", index + 1);
        let x = right_edge - ruler.width(&label, 8.5, Face::Regular);
        page.texts.push(Text {
            x,
            y,
            size: 8.5,
            face: Face::Regular,
            color: GREY,
            text: label,
        });
    }

    flow.pages
}

/// Writes `sheet` as a PDF.
pub fn render(sheet: &Sheet, compression: Compression) -> laravel::Result<Rendered> {
    let bad = |what: &str| laravel::Error::msg(format!("the PDF fonts can't be used: {what}"));
    let regular_bytes = fonts::overpass()?;
    let bold_bytes = fonts::overpass_bold()?;
    let regular = Metrics::read(Arc::clone(&regular_bytes)).ok_or_else(|| bad("Overpass Regular"))?;
    let bold = Metrics::read(Arc::clone(&bold_bytes)).ok_or_else(|| bad("Overpass Bold"))?;

    // Noto Sans SC is read only when some character has no glyph in Overpass.
    let every_text = || {
        let mut texts: Vec<&str> = vec![&sheet.title, &sheet.number, &sheet.date, &sheet.agency_name];
        texts.extend(sheet.agency_lines.iter().map(String::as_str));
        for block in [&sheet.left, &sheet.right] {
            texts.push(&block.heading);
            texts.extend(block.lines.iter().map(String::as_str));
        }
        for (what, amount) in &sheet.table {
            texts.extend([what.as_str(), amount.as_str()]);
        }
        for (label, amount) in &sheet.totals {
            texts.extend([label.as_str(), amount.as_str()]);
        }
        texts.extend(sheet.notes.iter().map(String::as_str));
        texts
    };
    let lacking = every_text()
        .iter()
        .any(|text| text.chars().any(|character| !regular.has(character)));
    let noto_bytes = if lacking { Some(fonts::noto()?) } else { None };
    let noto = noto_bytes
        .as_ref()
        .map(|bytes| Metrics::read(Arc::clone(bytes)).ok_or_else(|| bad("Noto Sans SC")))
        .transpose()?;

    let ruler = Ruler { regular, bold, noto };
    let pages = lay_out(sheet, &ruler);

    let font = |bytes: &Arc<Vec<u8>>| Font::new(Arc::clone(bytes).into(), 0).ok_or_else(|| bad("a font file"));
    let (regular_font, bold_font) = (font(&regular_bytes)?, font(&bold_bytes)?);
    let noto_font = noto_bytes.as_ref().map(font).transpose()?;

    let mut document = Document::new_with(SerializeSettings {
        compress_content_streams: compression == Compression::On,
        ..SerializeSettings::default()
    });
    document.set_metadata(
        Metadata::new()
            .title(format!("{} {}", sheet.title, sheet.number))
            .creator(sheet.agency_name.clone()),
    );

    for page in &pages {
        let settings = PageSettings::from_wh(WIDTH, HEIGHT).ok_or_else(|| bad("the page size"))?;
        let mut pdf_page = document.start_page_with(settings);
        let mut surface = pdf_page.surface();
        let fill = |(red, green, blue): (u8, u8, u8)| Fill {
            paint: rgb::Color::new(red, green, blue).into(),
            opacity: NormalizedF32::ONE,
            rule: Default::default(),
        };

        for bar in &page.bars {
            if let Some(rect) = Rect::from_xywh(bar.x, bar.y, bar.width, bar.height) {
                let mut builder = PathBuilder::new();
                builder.push_rect(rect);
                if let Some(path) = builder.finish() {
                    surface.set_fill(Some(fill(bar.color)));
                    surface.draw_path(&path);
                }
            }
        }

        for text in &page.texts {
            surface.set_fill(Some(fill(text.color)));
            let mut x = text.x;
            for (use_noto, run) in runs(&text.text, &ruler, text.face) {
                let font = match (use_noto, &noto_font, text.face) {
                    (true, Some(noto), _) => noto,
                    (_, _, Face::Bold) => &bold_font,
                    _ => &regular_font,
                };
                surface.draw_text(
                    Point::from_xy(x, text.y),
                    font.clone(),
                    text.size,
                    &run,
                    false,
                    TextDirection::Auto,
                );
                x += ruler.width(&run, text.size, text.face);
            }
        }

        surface.finish();
        pdf_page.finish();
    }

    let bytes = document
        .finish()
        .map_err(|error| laravel::Error::msg(format!("the PDF can't be written: {error:?}")))?;

    Ok(Rendered {
        bytes,
        pages: pages.len(),
        used_noto: noto_font.is_some(),
    })
}

/// Splits `text` into runs that one font sets: Overpass where it has the character, Noto Sans SC where it has not.
fn runs(text: &str, ruler: &Ruler, face: Face) -> Vec<(bool, String)> {
    let latin = match face {
        Face::Regular => &ruler.regular,
        Face::Bold => &ruler.bold,
    };
    let mut runs: Vec<(bool, String)> = Vec::new();
    for character in text.chars() {
        let noto = !latin.has(character) && ruler.noto.as_ref().is_some_and(|noto| noto.has(character));
        match runs.last_mut() {
            Some((last, run)) if *last == noto => run.push(character),
            _ => runs.push((noto, character.to_string())),
        }
    }

    runs
}
