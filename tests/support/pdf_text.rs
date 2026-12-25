//! Reads the text out of a PDF that was written without compression, as a reader would see it: the glyphs of each line
//! of each page, turned back into characters by the `ToUnicode` table of the font that drew them. It is as much of a PDF
//! reader as the tests need, and no more.

use std::collections::HashMap;

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// The text of `object` (`12 0 obj ... endobj`) in the file, or nothing.
fn object(file: &str, number: u32) -> Option<&str> {
    let start = file.find(&format!("\n{number} 0 obj"))? + 1;
    let end = file[start..].find("endobj")? + start;

    Some(&file[start..end])
}

/// The reference after `/Key` in a dictionary: `/ToUnicode 16 0 R` is 16.
fn reference(text: &str, key: &str) -> Option<u32> {
    let after = &text[text.find(key)? + key.len()..];

    after.split_whitespace().next()?.parse().ok()
}

/// The code to character table of a `ToUnicode` stream: its `bfchar` and `bfrange` lines.
fn unicode_table(cmap: &str) -> HashMap<u16, String> {
    let mut table = HashMap::new();
    let hex = |text: &str| u32::from_str_radix(text.trim_matches(['<', '>']), 16).ok();
    let characters = |text: &str| -> String {
        let digits = text.trim_matches(['<', '>']);
        let units: Vec<u16> = (0..digits.len() / 4)
            .filter_map(|index| u16::from_str_radix(&digits[index * 4..index * 4 + 4], 16).ok())
            .collect();

        String::from_utf16_lossy(&units)
    };

    let mut mode = "";
    for line in cmap.lines() {
        let line = line.trim();
        if line.ends_with("beginbfchar") {
            mode = "char";
        } else if line.ends_with("beginbfrange") {
            mode = "range";
        } else if line.starts_with("end") {
            mode = "";
        } else if mode == "char" {
            let mut parts = line.split_whitespace();
            if let (Some(code), Some(text)) = (parts.next().and_then(hex), parts.next()) {
                table.insert(code as u16, characters(text));
            }
        } else if mode == "range" {
            let mut parts = line.split_whitespace();
            if let (Some(low), Some(high), Some(text)) =
                (parts.next().and_then(hex), parts.next().and_then(hex), parts.next())
            {
                let first = u32::from_str_radix(text.trim_matches(['<', '>']), 16).unwrap_or(0);
                for code in low..=high {
                    if let Some(character) = char::from_u32(first + code - low) {
                        table.insert(code as u16, character.to_string());
                    }
                }
            }
        }
    }

    table
}

/// The bytes of the strings of one `TJ` array: `[(\000\001)-1(\000\002)]`. A string may hold brackets of its own, without
/// a backslash, when they are balanced.
fn strings(array: &str) -> Vec<u8> {
    let bytes = array.as_bytes();
    let (mut out, mut at) = (Vec::new(), 0);
    let mut depth = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if depth == 0 {
            depth = usize::from(byte == b'(');
            at += 1;
        } else if byte == b')' && depth == 1 {
            depth = 0;
            at += 1;
        } else if byte == b'\\' {
            at += 1;
            let escaped = bytes[at];
            if (b'0'..=b'7').contains(&escaped) {
                let (mut value, mut digits) = (0u32, 0);
                while digits < 3 && at < bytes.len() && (b'0'..=b'7').contains(&bytes[at]) {
                    value = value * 8 + u32::from(bytes[at] - b'0');
                    at += 1;
                    digits += 1;
                }
                out.push(value as u8);
            } else {
                out.push(match escaped {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'b' => 8,
                    b'f' => 12,
                    other => other,
                });
                at += 1;
            }
        } else {
            match byte {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            out.push(byte);
            at += 1;
        }
    }

    out
}

/// The lines of a content stream, which break at a newline that is not inside a string: the bytes of a glyph code may
/// be anything, a newline and the letters of an operator included.
fn operations(stream: &str) -> Vec<String> {
    let (mut lines, mut line) = (Vec::new(), String::new());
    let (mut depth, mut escaped) = (0, false);
    for character in stream.chars() {
        if depth > 0 {
            line.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '(' {
                depth += 1;
            } else if character == ')' {
                depth -= 1;
            }
        } else if character == '\n' {
            lines.push(std::mem::take(&mut line));
        } else {
            depth = usize::from(character == '(');
            line.push(character);
        }
    }
    lines.push(line);

    lines
}

/// The lines of text of each page of `pdf`, in the order they were drawn.
pub fn pages(pdf: &[u8]) -> Vec<Vec<String>> {
    let file = latin1(pdf);
    let mut result = Vec::new();

    let page_objects: Vec<u32> = file
        .match_indices("/Type/Page/")
        .filter_map(|(at, _)| {
            let start = file[..at].rfind(" 0 obj")?;
            let begin = file[..start].rfind('\n')? + 1;
            file[begin..start].trim().parse().ok()
        })
        .collect();

    for number in page_objects {
        let page = object(&file, number).unwrap_or_default();
        let resources = reference(page, "/Resources")
            .and_then(|id| object(&file, id))
            .unwrap_or_default();
        let contents = reference(page, "/Contents")
            .and_then(|id| object(&file, id))
            .unwrap_or_default();

        // /f0 4 0 R: the name of each font on the page, and its table.
        let mut tables: HashMap<String, HashMap<u16, String>> = HashMap::new();
        for part in resources.split("/f").skip(1) {
            let name = format!("f{}", part.split_whitespace().next().unwrap_or_default());
            let font = part.split_whitespace().nth(1).and_then(|id| id.parse::<u32>().ok());
            let cmap = font
                .and_then(|id| object(&file, id))
                .and_then(|font| reference(font, "/ToUnicode"))
                .and_then(|id| object(&file, id));
            tables.insert(name, cmap.map(unicode_table).unwrap_or_default());
        }

        let stream = contents.split("stream\n").nth(1).unwrap_or_default();
        let mut lines = Vec::new();
        for operation in operations(stream) {
            let Some(block) = operation.strip_prefix("BT ") else {
                continue;
            };
            let font = block
                .split('/')
                .find_map(|part| part.split_whitespace().next().filter(|name| name.starts_with('f')))
                .unwrap_or("f0");
            let Some(array) = block
                .split_once('[')
                .and_then(|(_, rest)| rest.rsplit_once(']'))
                .map(|(array, _)| array)
            else {
                continue;
            };
            let table = tables.get(font).cloned().unwrap_or_default();
            let line: String = strings(array)
                .chunks(2)
                .filter(|code| code.len() == 2)
                .map(|code| {
                    table
                        .get(&u16::from_be_bytes([code[0], code[1]]))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
            lines.push(line);
        }
        result.push(lines);
    }

    result
}

/// All the text of the document, one line to a row.
pub fn text(pdf: &[u8]) -> String {
    pages(pdf).into_iter().flatten().collect::<Vec<_>>().join("\n")
}
