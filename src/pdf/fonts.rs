//! The fonts of the PDFs. Overpass sets the text. Noto Sans SC sets the characters that Overpass lacks, such as the
//! Chinese in a guest's name, and is read from its file only when a document holds one. Both are files in
//! `resources/fonts`, found from the directory the app runs in, as `database/demo` is, so a build that ships the
//! repository ships them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Where the font files are, from the directory the app runs in.
pub const FONT_DIR: &str = "resources/fonts";

const OVERPASS: &str = "Overpass-Regular.ttf";
const OVERPASS_BOLD: &str = "Overpass-Bold.ttf";
const NOTO: &str = "NotoSansSC-Regular.otf";

/// The font directory: the one beside the running app, else the one the app was built from.
fn directory() -> PathBuf {
    let here = PathBuf::from(FONT_DIR);
    if here.join(OVERPASS).exists() {
        return here;
    }

    Path::new(env!("CARGO_MANIFEST_DIR")).join(FONT_DIR)
}

/// The bytes of one font file, read once. A missing file says which one, and where it looked.
fn read(file: &str) -> laravel::Result<Arc<Vec<u8>>> {
    let path = directory().join(file);
    let bytes = std::fs::read(&path)
        .map_err(|error| laravel::Error::msg(format!("the PDF font {} can't be read: {error}", path.display())))?;

    Ok(Arc::new(bytes))
}

fn cached(cell: &'static OnceLock<Arc<Vec<u8>>>, file: &str) -> laravel::Result<Arc<Vec<u8>>> {
    if let Some(bytes) = cell.get() {
        return Ok(Arc::clone(bytes));
    }
    let bytes = read(file)?;

    Ok(Arc::clone(cell.get_or_init(|| bytes)))
}

pub fn overpass() -> laravel::Result<Arc<Vec<u8>>> {
    static CELL: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    cached(&CELL, OVERPASS)
}

pub fn overpass_bold() -> laravel::Result<Arc<Vec<u8>>> {
    static CELL: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    cached(&CELL, OVERPASS_BOLD)
}

/// Noto Sans SC, which is 8 MB, so it is only read when a document needs it.
pub fn noto() -> laravel::Result<Arc<Vec<u8>>> {
    static CELL: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    cached(&CELL, NOTO)
}

/// What a font file says about the characters it holds and how wide each one is: enough to choose a font for a
/// character and to wrap a line, read from its `cmap`, `hmtx`, `hhea` and `head` tables.
pub struct Metrics {
    data: Arc<Vec<u8>>,
    cmap: usize,
    cmap_format: u16,
    hmtx: usize,
    advances: usize,
    glyphs: usize,
    units_per_em: f32,
}

impl Metrics {
    pub fn read(data: Arc<Vec<u8>>) -> Option<Self> {
        let table = |tag: &[u8; 4]| -> Option<usize> {
            let count = u16_at(&data, 4)? as usize;
            (0..count).find_map(|index| {
                let record = 12 + index * 16;
                (data.get(record..record + 4)? == tag)
                    .then(|| u32_at(&data, record + 8).map(|offset| offset as usize))?
            })
        };
        let head = table(b"head")?;
        let hhea = table(b"hhea")?;
        let maxp = table(b"maxp")?;
        let cmap = table(b"cmap")?;
        let hmtx = table(b"hmtx")?;

        let subtables = u16_at(&data, cmap + 2)? as usize;
        let mut chosen = None;
        for index in 0..subtables {
            let record = cmap + 4 + index * 8;
            let (platform, encoding) = (u16_at(&data, record)?, u16_at(&data, record + 2)?);
            let offset = cmap + u32_at(&data, record + 4)? as usize;
            let format = u16_at(&data, offset)?;
            let usable = matches!(
                (platform, encoding, format),
                (3, 10, 12) | (0, _, 12) | (3, 1, 4) | (0, _, 4)
            );
            // A format 12 table covers every plane, so it wins over format 4.
            if usable && chosen.is_none_or(|(_, best)| format == 12 && best != 12) {
                chosen = Some((offset, format));
            }
        }
        let (cmap, cmap_format) = chosen?;

        Some(Self {
            units_per_em: f32::from(u16_at(&data, head + 18)?),
            advances: u16_at(&data, hhea + 34)? as usize,
            glyphs: u16_at(&data, maxp + 4)? as usize,
            cmap,
            cmap_format,
            hmtx,
            data,
        })
    }

    /// The glyph the font has for `character`, if it has one.
    pub fn glyph(&self, character: char) -> Option<u16> {
        let code = character as u32;
        let data = &self.data;
        let glyph = match self.cmap_format {
            12 => {
                let groups = u32_at(data, self.cmap + 12)? as usize;
                let (mut low, mut high) = (0, groups);
                let mut found = None;
                while low < high {
                    let middle = (low + high) / 2;
                    let group = self.cmap + 16 + middle * 12;
                    let (start, end) = (u32_at(data, group)?, u32_at(data, group + 4)?);
                    if code < start {
                        high = middle;
                    } else if code > end {
                        low = middle + 1;
                    } else {
                        found = Some(u32_at(data, group + 8)? + (code - start));
                        break;
                    }
                }
                found?
            }
            _ => {
                if code > 0xFFFF {
                    return None;
                }
                let table = self.cmap;
                let segments = (u16_at(data, table + 6)? / 2) as usize;
                let ends = table + 14;
                let starts = ends + segments * 2 + 2;
                let deltas = starts + segments * 2;
                let ranges = deltas + segments * 2;
                let segment = (0..segments)
                    .find(|index| u16_at(data, ends + index * 2).is_some_and(|end| u32::from(end) >= code))?;
                let start = u32::from(u16_at(data, starts + segment * 2)?);
                if code < start {
                    return None;
                }
                let delta = u32::from(u16_at(data, deltas + segment * 2)?);
                let range = u32::from(u16_at(data, ranges + segment * 2)?);
                if range == 0 {
                    (code + delta) & 0xFFFF
                } else {
                    let at = ranges + segment * 2 + range as usize + (code - start) as usize * 2;
                    let glyph = u32::from(u16_at(data, at)?);
                    if glyph == 0 { 0 } else { (glyph + delta) & 0xFFFF }
                }
            }
        };

        (glyph != 0 && (glyph as usize) < self.glyphs).then_some(glyph as u16)
    }

    pub fn has(&self, character: char) -> bool {
        character.is_control() || self.glyph(character).is_some()
    }

    /// The width of `character` in a font of `size` points, or a half em for one the font lacks.
    pub fn width(&self, character: char, size: f32) -> f32 {
        let Some(glyph) = self.glyph(character) else {
            return size * 0.5;
        };
        let index = (glyph as usize).min(self.advances.saturating_sub(1));
        let advance = u16_at(&self.data, self.hmtx + index * 4).unwrap_or(0);

        f32::from(advance) / self.units_per_em * size
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
