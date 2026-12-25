//! What the app keeps of a card: the last four digits, and nothing else. A full number, an expiry or a security code
//! is not asked for, accepted or stored anywhere, and a message about a bad value never repeats the value.

/// The last four digits of a card, or `None` when none were given. Anything else is refused: letters, spaces, a fifth
/// digit, a whole number.
pub fn last_four(text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }

    if text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(Some(text.to_string()))
    } else {
        Err("Enter the last four digits of the card, and nothing more.")
    }
}

/// Whether free text holds what looks like a whole card number: a run of 13 digits or more, which spaces or dashes may
/// split. A name, a note or a phone number never has one. A booking's text fields ask it, so that a number typed into
/// them by mistake is refused, never stored.
pub fn looks_like_a_number(text: &str) -> bool {
    let mut run = 0;
    for character in text.chars() {
        match character {
            '0'..='9' => {
                run += 1;
                if run >= 13 {
                    return true;
                }
            }
            ' ' | '-' => {}
            _ => run = 0,
        }
    }

    false
}
