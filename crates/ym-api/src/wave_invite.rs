//! Yandex Music web v4.1880.2 (Collection > multivibes): on successful
//! createRoom(), take result.id and format /multivibe/:roomId using
//! encodeURIComponent on the opaque ID. /myvibe is a different feature.

pub(crate) fn valid_created_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 1024 && !matches!(id, "." | "..")
        && !id.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\u{feff}')
}

/// An invitation, not a request target. No extra API call, join, share token,
/// name, seed or account ID is needed. Never interpolate an unescaped ID.
pub fn room_invite_url(id: &str) -> Option<String> {
    if !valid_created_id(id) {
        return None;
    }
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut url = String::from("https://music.yandex.ru/multivibe/");
    for b in id.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            url.push(b as char);
        } else {
            url.push('%');
            url.push(HEX[(b >> 4) as usize] as char);
            url.push(HEX[(b & 15) as usize] as char);
        }
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirrors_official_web_single_segment_encoding() {
        for (id, suffix) in [
            ("Room-1._~!()*'", "Room-1._~!()*'"),
            ("room:я", "room%3A%D1%8F"),
            ("x/y?z#q\\x", "x%2Fy%3Fz%23q%5Cx"),
            ("%2e%2e", "%252e%252e"),
            ("https://other.invalid", "https%3A%2F%2Fother.invalid"),
        ] {
            assert_eq!(room_invite_url(id), Some(format!("https://music.yandex.ru/multivibe/{suffix}")));
        }
    }
    #[test]
    fn rejects_empty_dot_segments_controls_spaces_and_oversize_ids() {
        for id in ["", ".", "..", " 12", "12\n", "x\u{85}", "x\u{feff}", "x\u{a0}y", &"я".repeat(513)] {
            assert!(room_invite_url(id).is_none());
        }
        assert!(room_invite_url(&"я".repeat(512)).is_some());
    }
}
