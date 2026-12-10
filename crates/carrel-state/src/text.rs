//! Bytes as text: the one rule every way into the reader shares.
//!
//! A file and a pipe used to disagree. `printf 'caf\xe9' | carrel` decoded
//! lossily and opened, while the same bytes through `--plain -`, `--render -`,
//! `carrel | cat` or as a FILE died with `stream did not contain valid
//! UTF-8` — so a Windows-1252 README with one stray byte could not be read
//! at all. Now every path decodes the same way: invalid sequences become
//! U+FFFD and the rest of the document reads, and only something that is
//! plainly not text (a NUL byte early on, or more replacement than text) is
//! refused.
//!
//! NO RATATUI — `scripts/check-discipline.sh` rule 7.

/// How far into the bytes a NUL marks them as binary — git's own window
/// (`buffer_is_binary`), and the rule `grep` and `diff` follow too.
const SNIFF: usize = 8000;

/// Decodes a byte stream into `String`s across arbitrary chunk boundaries.
///
/// Chunk boundaries do not respect character boundaries, so a partial
/// multi-byte sequence at the end of a push is held back and prepended to
/// the next one — never lossily split. Genuinely invalid bytes become
/// U+FFFD, exactly as [`String::from_utf8_lossy`] would place them.
#[derive(Debug, Default)]
pub struct Utf8Carry {
    carry: Vec<u8>,
    replaced: usize,
}

impl Utf8Carry {
    /// Decode everything decodable, holding back a trailing partial char.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.carry.extend_from_slice(bytes);
        let buf = std::mem::take(&mut self.carry);
        let mut rest = buf.as_slice();
        let mut out = String::with_capacity(buf.len());
        loop {
            match std::str::from_utf8(rest) {
                Ok(valid) => {
                    out.push_str(valid);
                    break;
                }
                Err(error) => {
                    let (valid, invalid) = rest.split_at(error.valid_up_to());
                    out.push_str(std::str::from_utf8(valid).expect("valid UTF-8 prefix"));
                    match error.error_len() {
                        // Only an incomplete trailing character crosses a read.
                        None => {
                            self.carry.extend_from_slice(invalid);
                            break;
                        }
                        Some(n) => {
                            out.push('\u{FFFD}');
                            self.replaced += 1;
                            rest = &invalid[n..];
                        }
                    }
                }
            }
        }
        out
    }

    /// How many invalid sequences have been replaced so far.
    #[must_use]
    pub const fn replaced(&self) -> usize {
        self.replaced
    }

    /// EOF: whatever is still held back will never complete; show it lossily.
    #[must_use]
    pub fn finish(self) -> String {
        String::from_utf8_lossy(&self.carry).into_owned()
    }
}

/// A whole document's bytes as text, and how many sequences were replaced.
///
/// Binary is an `InvalidData` error: a NUL in the first 8000 bytes (git's
/// rule), whatever else the bytes are — ASCII written as UTF-16 with no BOM
/// is valid UTF-8 and every other byte a NUL, and opened as spaced-out
/// noise; a markdown file never holds one. Otherwise valid UTF-8 is taken
/// as it is, without a copy, and anything else decodes lossily unless
/// replacement characters make up more than a quarter of what decoded. A Latin-1 page has one bad byte per accented
/// letter; an image or an archive is mostly bad bytes.
///
/// # Errors
///
/// `InvalidData` when the bytes are not UTF-8 and look binary.
pub fn decode_document(bytes: Vec<u8>) -> std::io::Result<(String, usize)> {
    decode_document_bounded(bytes, usize::MAX)
}

/// Decode a whole document whose UTF-8 representation must fit `max_bytes`.
///
/// # Errors
///
/// As [`decode_document`], or `FileTooLarge` when decoding would exceed the limit.
pub fn decode_document_bounded(
    bytes: Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<(String, usize)> {
    let too_large = || {
        std::io::Error::new(
            std::io::ErrorKind::FileTooLarge,
            format!("document exceeds {max_bytes} bytes as UTF-8"),
        )
    };
    if bytes.len() > max_bytes {
        return Err(too_large());
    }
    let not_text = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "this is not text — carrel reads markdown and other text files",
        )
    };
    if bytes[..bytes.len().min(SNIFF)].contains(&0) {
        return Err(not_text());
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return Ok((text, 0)),
        Err(e) => e.into_bytes(),
    };
    // Count before allocating. One invalid byte occupies three bytes as U+FFFD.
    let mut decoded_len = bytes.len();
    let mut replaced = 0usize;
    let mut chars = 0usize;
    for chunk in bytes.utf8_chunks() {
        chars += chunk.valid().chars().count();
        if !chunk.invalid().is_empty() {
            decoded_len = decoded_len
                .checked_add(char::REPLACEMENT_CHARACTER.len_utf8() - chunk.invalid().len())
                .filter(|&len| len <= max_bytes)
                .ok_or_else(too_large)?;
            chars += 1;
            replaced += 1;
        }
    }
    if replaced > chars / 4 {
        return Err(not_text());
    }
    let mut text = String::with_capacity(decoded_len);
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        if !chunk.invalid().is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
        }
    }
    Ok((text, replaced))
}

/// Why a document would not open, said the way a person would say it.
///
/// `std`'s own wording reaches the screen as
/// `No such file or directory (os error 2)` and
/// `stream did not contain valid UTF-8` — accurate, and noise to someone
/// whose way into a terminal (or a window) was an AI agent handing them a
/// file. The errno tail in particular tells a reader nothing they can act on.
#[must_use]
pub fn open_failure_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::NotFound => "there is no such file".to_string(),
        K::PermissionDenied => "you do not have permission to read it".to_string(),
        // `read_to_string` on a binary. Carrel reads text; saying which is
        // the whole of what the reader needs to know.
        K::InvalidData => {
            "this is not text — carrel reads markdown and other text files".to_string()
        }
        _ => e.to_string(),
    }
}

/// Reading speed for every time estimate, in words a minute. Deliberately
/// not configurable: it is a hint, and one figure keeps both readers and the
/// file list's "continue reading" row saying the same thing.
pub const READING_WPM: u32 = 200;

/// Minutes left to read `words` words with the fraction `read` (0 to 1)
/// already read, to the nearest minute; `None` under half a minute, where
/// "0 min left" would tell a reader nothing.
#[must_use]
pub fn minutes_left(words: usize, read: f64) -> Option<u32> {
    let read = if read.is_nan() {
        0.0
    } else {
        read.clamp(0.0, 1.0)
    };
    #[allow(clippy::cast_precision_loss)]
    let left = words as f64 * (1.0 - read) / f64::from(READING_WPM);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = left.round().min(f64::from(u32::MAX)) as u32;
    (minutes >= 1).then_some(minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_size_counts_replacements_before_allocating_the_result() {
        let raw = b"valid\xff".to_vec();
        assert_eq!(
            decode_document_bounded(raw.clone(), 7).unwrap_err().kind(),
            std::io::ErrorKind::FileTooLarge
        );
        assert_eq!(
            decode_document_bounded(raw, 8).unwrap(),
            ("valid�".to_string(), 1)
        );
    }

    #[test]
    fn utf8_is_taken_whole_and_nothing_is_replaced() {
        let (text, n) = decode_document("café # ok\n".as_bytes().to_vec()).unwrap();
        assert_eq!((text.as_str(), n), ("café # ok\n", 0));
    }

    /// The Windows-1252 README with one stray byte: it reads, with the byte
    /// shown as U+FFFD and counted so the reader can say so.
    #[test]
    fn a_mostly_text_document_with_stray_bytes_decodes_lossily() {
        let (text, n) = decode_document(b"# caf\xe9\n\nna\xefve latin1\n".to_vec()).unwrap();
        assert_eq!(text, "# caf\u{FFFD}\n\nna\u{FFFD}ve latin1\n");
        assert_eq!(n, 2);
    }

    #[test]
    fn a_truncated_last_character_is_counted() {
        let (text, n) = decode_document(b"ok \xe2\x82".to_vec()).unwrap();
        assert_eq!((text.as_str(), n), ("ok \u{FFFD}", 1));
    }

    #[test]
    fn what_looks_binary_is_still_refused() {
        // A PNG's signature: invalid UTF-8 with a NUL soon after.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        let e = decode_document(png).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
        assert!(e.to_string().contains("not text"), "{e}");
        // No NUL, but more garbage than text.
        assert!(decode_document(vec![0xff; 64]).is_err());
        assert!(decode_document(b"ab\xff\xfe\xfd".to_vec()).is_err());
    }

    /// A NUL makes bytes binary even when they are valid UTF-8: ASCII
    /// written as UTF-16 with no BOM is exactly that, and opened as noise.
    #[test]
    fn a_nul_is_binary_even_in_valid_utf8() {
        let utf16: Vec<u8> = "# Title\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(
            std::str::from_utf8(&utf16).is_ok(),
            "the case is valid UTF-8"
        );
        assert!(decode_document(utf16).is_err());
        assert!(decode_document(b"a\0b".to_vec()).is_err());
        assert_eq!(
            decode_document(b"plain\n".to_vec()).unwrap(),
            ("plain\n".to_string(), 0)
        );
    }

    #[test]
    fn minutes_left_rounds_and_goes_quiet_under_half_a_minute() {
        use super::minutes_left;
        assert_eq!(minutes_left(4000, 0.36), Some(13));
        assert_eq!(minutes_left(300, 0.0), Some(2)); // 1.5 rounds up
        assert_eq!(minutes_left(290, 0.0), Some(1));
        assert_eq!(minutes_left(99, 0.0), None);
        assert_eq!(minutes_left(4000, 1.0), None);
        assert_eq!(minutes_left(0, 0.0), None);
        assert_eq!(minutes_left(4000, 2.0), None);
        assert_eq!(minutes_left(4000, -1.0), Some(20));
        assert_eq!(minutes_left(4000, f64::NAN), Some(20));
    }
}
