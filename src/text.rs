//! Byte-order marks. Everything downstream (trigrams, binary detection, the
//! regex scan) works on UTF-8, so a file that announces another encoding is
//! converted first. Same rules as ripgrep's default (`--encoding auto`): the
//! BOM decides, nothing is guessed, and the BOM itself is not part of line 1.

use std::borrow::Cow;

/// The UTF-8 view of a file's contents. Files without a BOM are returned
/// as-is, whatever bytes they hold.
pub fn to_utf8(data: &[u8]) -> Cow<'_, [u8]> {
    match data {
        [0xEF, 0xBB, 0xBF, rest @ ..] => Cow::Borrowed(rest),
        [0xFF, 0xFE, rest @ ..] => Cow::Owned(from_utf16(rest, u16::from_le_bytes)),
        [0xFE, 0xFF, rest @ ..] => Cow::Owned(from_utf16(rest, u16::from_be_bytes)),
        _ => Cow::Borrowed(data),
    }
}

/// Unpaired surrogates and a trailing odd byte become U+FFFD, like ripgrep.
fn from_utf16(data: &[u8], unit: fn([u8; 2]) -> u16) -> Vec<u8> {
    let pairs = data.chunks_exact(2);
    let odd_byte = !pairs.remainder().is_empty();
    let mut out = String::with_capacity(data.len() / 2 + 3);
    out.extend(
        char::decode_utf16(pairs.map(|b| unit([b[0], b[1]])))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
    );
    if odd_byte {
        out.push(char::REPLACEMENT_CHARACTER);
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str, unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
        s.encode_utf16().flat_map(unit).collect()
    }

    #[test]
    fn no_bom_is_untouched() {
        for data in [&b""[..], b"a", b"plain", b"\xff", b"a\0b\0", b"\xef\xbb"] {
            assert!(matches!(to_utf8(data), Cow::Borrowed(d) if d == data));
        }
    }

    #[test]
    fn utf8_bom_is_dropped() {
        assert_eq!(&*to_utf8(b"\xef\xbb\xbfabc"), b"abc");
        assert_eq!(&*to_utf8(b"\xef\xbb\xbf"), b"");
    }

    #[test]
    fn utf16_both_byte_orders() {
        let s = "line 1\r\n駅 Straße 😀\r\n";
        let bom = format!("\u{feff}{s}");
        assert_eq!(&*to_utf8(&utf16(&bom, u16::to_le_bytes)), s.as_bytes());
        assert_eq!(&*to_utf8(&utf16(&bom, u16::to_be_bytes)), s.as_bytes());
        assert_eq!(&*to_utf8(b"\xff\xfe"), b"");
    }

    #[test]
    fn utf16_damage_becomes_replacement_chars() {
        // A high surrogate without its partner.
        let lone = b"\xff\xfea\0\x3d\xd8b\0";
        assert_eq!(&*to_utf8(lone), "a\u{fffd}b".as_bytes());
        // Cut in the middle of a code unit.
        assert_eq!(&*to_utf8(b"\xff\xfea\0b"), "a\u{fffd}".as_bytes());
    }
}
