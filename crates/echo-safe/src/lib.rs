//! STUB (red first): passes the text through unchanged.
#![no_std]

use core::fmt;

/// Untrusted text, as it should be written to the serial log.
pub struct Escaped<'a>(pub &'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
