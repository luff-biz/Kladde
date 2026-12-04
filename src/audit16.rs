// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 16 (part 0): tests for the findings of the audit of round 14 that
//! can be checked without GTK. They failed before their fixes (README).

#[cfg(test)]
mod tests {
    use crate::textio::{decode, DecodeError};

    // 0c: control characters that real text files contain are no binary sign
    #[test]
    fn c_text_with_control_characters_is_text() {
        let fix: String = (0..40).map(|i| format!("8=FIX.4.2\x019={i}\x0135=A\x0149=SENDER\x0156=TARGET\x0110=000\x01\n")).collect();
        let man: String = (0..40).map(|_| "N\x08NA\x08AM\x08ME\x08E\n     ls \x08_l\x08_i\x08_s\x08_t\n").collect();
        let other: String = (0..40).map(|_| "bell\x07 vt\x0b us\x1f del\x7f text\n").collect();
        for (name, t) in [("FIX log (SOH)", fix), ("man page (backspace)", man), ("BEL/VT/US/DEL", other)] {
            assert!(decode(t.as_bytes(), None).is_ok(), "{name} must open as text");
        }
    }

    // 0c: real binary data is still recognised, and the message says what it found
    #[test]
    fn c_binary_message_is_correct() {
        let mut x: u32 = 777;
        let bytes: Vec<u8> = (0..4000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                ((x % 255) + 1) as u8
            })
            .collect();
        let e = decode(&bytes, None).unwrap_err();
        assert!(!e.to_string().contains("Nullbytes"), "no NUL in the data: {e}");
        assert!(matches!(e, DecodeError::Binary { nul: false }));
        let e = decode(b"abc\0def", None).unwrap_err();
        assert!(e.to_string().contains("Nullbytes"));
        // "Trotzdem öffnen": as text, NUL as U+FFFD, lossy
        let d = crate::textio::decode_lenient(b"ab\0c\n");
        assert_eq!((d.text.as_str(), d.lossy), ("ab\u{FFFD}c\n", true));
    }
}

#[cfg(test)]
mod line_ends {
    use crate::lineops::assign_line_ends;

    fn o(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    fn n(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // 0a: endings travel with sorted/moved lines; positional for changed lines
    #[test]
    fn a_line_ends_are_kept() {
        let old = o(&[("b", "\r\n"), ("a", "\n"), ("c", "")]);
        assert_eq!(assign_line_ends(&old, &n(&["a", "b", "c"]), "\n"), o(&[("a", "\n"), ("b", "\r\n"), ("c", "")]));
        // the line moving to the end gives its ending to the one leaving the end
        assert_eq!(assign_line_ends(&old, &n(&["c", "a", "b"]), "\n"), o(&[("c", "\r\n"), ("a", "\n"), ("b", "")]));
        let old = o(&[("a ", "\r\n"), ("b ", "\n"), ("c", "\r\n")]);
        assert_eq!(assign_line_ends(&old, &n(&["a", "b", "c"]), "\n"), o(&[("a", "\r\n"), ("b", "\n"), ("c", "\r\n")]));
        let old = o(&[("a", "\r\n"), ("", "\n"), ("b", "\n"), ("", "\r\n"), ("c", "")]);
        assert_eq!(assign_line_ends(&old, &n(&["a", "b", "c"]), "\n"), o(&[("a", "\r\n"), ("b", "\n"), ("c", "")]));
        let old = o(&[("x", "\u{2029}"), ("y", "\n")]);
        assert_eq!(assign_line_ends(&old, &n(&["x", "y"]), "\n"), old);
    }
}
