//! Serial-log escaping for untrusted text the firmware echoes (#143).
//!
//! The firmware logs some text it did not write: the payload of a rejected notification or OTA announce, a
//! received `say`, the host in a scry reply. The log is read line by line (by people, by `tools/watch_soak.py`),
//! so a raw newline in such a payload would start a second log line whose content the sender chose, and an
//! ANSI escape would reach a terminal. [`Escaped`] writes every control character as text (below 0x20, DEL, and
//! the C1 controls U+0080..=U+009F, one of which, U+0085, is a line break to some readers and another, U+009B, a
//! CSI to some terminals) and the Unicode line and paragraph separators U+2028/U+2029, so one echo is always one
//! log line. Everything else, including a backslash and non-ASCII text, is
//! written unchanged: this is log-line safety, not a reversible encoding.
#![no_std]

use core::fmt::{self, Write};

/// Untrusted text, as it should be written to the serial log: `println!("{}", Escaped(text))`.
pub struct Escaped<'a>(pub &'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                '\t' => f.write_str("\\t")?,
                c if (c as u32) < 0x20 || c == '\u{7f}' => write!(f, "\\x{:02x}", c as u32)?,
                c if ('\u{80}'..='\u{9f}').contains(&c) || c == '\u{2028}' || c == '\u{2029}' => {
                    write!(f, "\\u{{{:x}}}", c as u32)?
                }
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}
