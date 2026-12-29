//! Pure, zero-dependency RFC 4648 base64 encoding and decoding.

use std::fmt;

const ENCODE_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Error returned when decoding malformed base64 input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Input contains a byte outside the allowed base64 alphabet.
    InvalidCharacter,
    /// Padding (`=`) is misplaced, incomplete, or followed by additional characters.
    InvalidPadding,
    /// Unpadded payload has an impossible length (`len % 4 == 1`).
    InvalidLength,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCharacter => f.write_str("invalid base64 character"),
            Self::InvalidPadding => f.write_str("invalid base64 padding"),
            Self::InvalidLength => f.write_str("truncated base64 payload"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Encodes `input` using the standard RFC 4648 base64 alphabet (`+`, `/`) with `=` padding.
pub fn encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ENCODE_TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(ENCODE_TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(ENCODE_TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ENCODE_TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decodes standard RFC 4648 base64 (`+`, `/`), ignoring ASCII whitespace, validating padding,
/// and rejecting malformed inputs whose unpadded length modulo 4 equals 1.
pub fn decode(input: &str) -> Result<Vec<u8>, DecodeError> {
    decode_inner(input, false)
}

/// Decodes base64 accepting both standard (`+`, `/`) and URL-safe (`-`, `_`) alphabets,
/// ignoring ASCII whitespace, validating padding, and rejecting malformed `len % 4 == 1` inputs.
pub fn decode_with_url_safe(input: &str) -> Result<Vec<u8>, DecodeError> {
    decode_inner(input, true)
}

fn decode_inner(input: &str, allow_url_safe: bool) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buf = [0u8; 4];
    let mut n = 0usize;
    let mut pad = 0usize;
    let mut finished_padded = false;

    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            if finished_padded || n < 2 {
                return Err(DecodeError::InvalidPadding);
            }
            buf[n] = 0;
            pad += 1;
            n += 1;
            if n == 4 {
                out.push((buf[0] << 2) | (buf[1] >> 4));
                if pad == 1 {
                    out.push((buf[1] << 4) | (buf[2] >> 2));
                }
                n = 0;
                pad = 0;
                finished_padded = true;
            }
            continue;
        }
        if pad > 0 || finished_padded {
            return Err(DecodeError::InvalidPadding);
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'-' if allow_url_safe => 62,
            b'_' if allow_url_safe => 63,
            _ => return Err(DecodeError::InvalidCharacter),
        };
        buf[n] = val;
        n += 1;
        if n == 4 {
            out.push((buf[0] << 2) | (buf[1] >> 4));
            out.push((buf[1] << 4) | (buf[2] >> 2));
            out.push((buf[2] << 6) | buf[3]);
            n = 0;
        }
    }

    if pad > 0 {
        return Err(DecodeError::InvalidPadding);
    }
    match n {
        0 => Ok(out),
        1 => Err(DecodeError::InvalidLength),
        2 => {
            out.push((buf[0] << 2) | (buf[1] >> 4));
            Ok(out)
        }
        3 => {
            out.push((buf[0] << 2) | (buf[1] >> 4));
            out.push((buf[1] << 4) | (buf[2] >> 2));
            Ok(out)
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4648_encode_and_decode_vectors() {
        let cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (b"Man", "TWFu"),
            (b"Ma", "TWE="),
            (b"M", "TQ=="),
            (b"hello world", "aGVsbG8gd29ybGQ="),
            (&[0x89, b'P', b'N', b'G'], "iVBORw=="),
            (&[0xfb, 0xff, 0xfe], "+//+"),
        ];
        for (raw, expected) in cases {
            assert_eq!(encode(raw), *expected);
            assert_eq!(decode(expected).unwrap(), *raw);
            assert_eq!(decode_with_url_safe(expected).unwrap(), *raw);
        }
    }

    #[test]
    fn decode_ignores_ascii_whitespace_and_handles_unpadded_inputs() {
        assert_eq!(decode("  \r\n\t ").unwrap(), b"");
        assert_eq!(decode("Zm9v\nYmFy\r\n").unwrap(), b"foobar");
        assert_eq!(decode("Zm 8= \t").unwrap(), b"fo");
        assert_eq!(decode("Zg").unwrap(), b"f");
        assert_eq!(decode("Zm8").unwrap(), b"fo");
    }

    #[test]
    fn url_safe_characters_only_accepted_by_url_safe_decoder() {
        // Standard "+//+" corresponds to URL-safe "-__-" for bytes [0xfb, 0xff, 0xfe].
        assert_eq!(decode("-__-"), Err(DecodeError::InvalidCharacter));
        assert_eq!(decode_with_url_safe("-__-").unwrap(), [0xfb, 0xff, 0xfe]);
        // Standard alphabet remains accepted in url-safe mode.
        assert_eq!(decode_with_url_safe("+//+").unwrap(), [0xfb, 0xff, 0xfe]);
    }

    #[test]
    fn decode_rejects_invalid_characters_padding_and_lengths() {
        assert_eq!(decode("not!valid@base64"), Err(DecodeError::InvalidCharacter));
        assert_eq!(decode_with_url_safe("not!valid@base64"), Err(DecodeError::InvalidCharacter));

        // Malformed lengths (unpadded len % 4 == 1).
        assert_eq!(decode("A"), Err(DecodeError::InvalidLength));
        assert_eq!(decode("Zm9vA"), Err(DecodeError::InvalidLength));
        assert_eq!(decode_with_url_safe("A"), Err(DecodeError::InvalidLength));
        assert_eq!(decode_with_url_safe("Zm9vA"), Err(DecodeError::InvalidLength));

        // Misplaced, incomplete, or trailing-data padding.
        for bad in ["=", "==", "===", "====", "=AAA", "A=AA", "A===", "Zg=", "Zg=A", "Zg==A", "Zg==Zg==", "Zg==="] {
            assert_eq!(decode(bad), Err(DecodeError::InvalidPadding), "expected InvalidPadding for {bad:?}");
            assert_eq!(
                decode_with_url_safe(bad),
                Err(DecodeError::InvalidPadding),
                "expected InvalidPadding for {bad:?}"
            );
        }
    }
}
