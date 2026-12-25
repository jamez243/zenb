// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure WHATWG Encoding Standard label normalization, Content-Type parsing, and
//! HTML charset sniffing for `ZenContainerFetch.sys.mjs`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentTypeInfo {
    pub mime_type: String,
    pub charset: Option<String>,
}

/// Normalizes a charset label according to the WHATWG Encoding Standard
/// (excluding replacement encodings, matching Gecko `TextDecoder` behavior
/// where replacement labels are rejected by `normalizeEncodingLabel`).
pub fn normalize_encoding_label(label: &str) -> Option<&'static str> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lowered = trimmed.to_ascii_lowercase();
    match lowered.as_str() {
        "unicode-1-1-utf-8" | "unicode11utf8" | "unicode20utf8" | "utf-8" | "utf8"
        | "x-unicode20utf8" => Some("utf-8"),
        "866" | "cp866" | "csibm866" | "ibm866" => Some("ibm866"),
        "csisolatin2" | "iso-8859-2" | "iso-ir-101" | "iso8859-2" | "iso88592" | "iso_8859-2"
        | "iso_8859-2:1987" | "l2" | "latin2" => Some("iso-8859-2"),
        "csisolatin3" | "iso-8859-3" | "iso-ir-109" | "iso8859-3" | "iso88593" | "iso_8859-3"
        | "iso_8859-3:1988" | "l3" | "latin3" => Some("iso-8859-3"),
        "csisolatin4" | "iso-8859-4" | "iso-ir-110" | "iso8859-4" | "iso88594" | "iso_8859-4"
        | "iso_8859-4:1988" | "l4" | "latin4" => Some("iso-8859-4"),
        "csisolatincyrillic" | "cyrillic" | "iso-8859-5" | "iso-ir-144" | "iso8859-5"
        | "iso88595" | "iso_8859-5" | "iso_8859-5:1988" => Some("iso-8859-5"),
        "arabic" | "asmo-708" | "csiso88596e" | "csiso88596i" | "csisolatinarabic" | "ecma-114"
        | "iso-8859-6" | "iso-8859-6-e" | "iso-8859-6-i" | "iso-ir-127" | "iso8859-6"
        | "iso88596" | "iso_8859-6" | "iso_8859-6:1987" => Some("iso-8859-6"),
        "csisolatingreek" | "ecma-118" | "elot_928" | "greek" | "greek8" | "iso-8859-7"
        | "iso-ir-126" | "iso8859-7" | "iso88597" | "iso_8859-7" | "iso_8859-7:1987"
        | "sun_eu_greek" => Some("iso-8859-7"),
        "csiso88598e" | "csisolatinhebrew" | "hebrew" | "iso-8859-8" | "iso-8859-8-e"
        | "iso-ir-138" | "iso8859-8" | "iso88598" | "iso_8859-8" | "iso_8859-8:1988" | "visual" => {
            Some("iso-8859-8")
        }
        "csiso88598i" | "iso-8859-8-i" | "logical" => Some("iso-8859-8-i"),
        "csisolatin6" | "iso-8859-10" | "iso-ir-157" | "iso8859-10" | "iso885910" | "l6"
        | "latin6" => Some("iso-8859-10"),
        "iso-8859-13" | "iso8859-13" | "iso885913" => Some("iso-8859-13"),
        "iso-8859-14" | "iso8859-14" | "iso885914" => Some("iso-8859-14"),
        "csisolatin9" | "iso-8859-15" | "iso8859-15" | "iso885915" | "iso_8859-15" | "l9" => {
            Some("iso-8859-15")
        }
        "iso-8859-16" => Some("iso-8859-16"),
        "cskoi8r" | "koi" | "koi8" | "koi8-r" | "koi8_r" => Some("koi8-r"),
        "koi8-ru" | "koi8-u" => Some("koi8-u"),
        "csmacintosh" | "mac" | "macintosh" | "x-mac-roman" => Some("macintosh"),
        "dos-874" | "iso-8859-11" | "iso8859-11" | "iso885911" | "tis-620" | "windows-874" => {
            Some("windows-874")
        }
        "cp1250" | "windows-1250" | "x-cp1250" => Some("windows-1250"),
        "cp1251" | "windows-1251" | "x-cp1251" => Some("windows-1251"),
        "ansi_x3.4-1968" | "ascii" | "cp1252" | "cp819" | "csisolatin1" | "ibm819"
        | "iso-8859-1" | "iso-ir-100" | "iso8859-1" | "iso88591" | "iso_8859-1"
        | "iso_8859-1:1987" | "l1" | "latin1" | "us-ascii" | "windows-1252" | "x-cp1252" => {
            Some("windows-1252")
        }
        "cp1253" | "windows-1253" | "x-cp1253" => Some("windows-1253"),
        "cp1254" | "csisolatin5" | "iso-8859-9" | "iso-ir-148" | "iso8859-9" | "iso88599"
        | "iso_8859-9" | "iso_8859-9:1989" | "l5" | "latin5" | "windows-1254" | "x-cp1254" => {
            Some("windows-1254")
        }
        "cp1255" | "windows-1255" | "x-cp1255" => Some("windows-1255"),
        "cp1256" | "windows-1256" | "x-cp1256" => Some("windows-1256"),
        "cp1257" | "windows-1257" | "x-cp1257" => Some("windows-1257"),
        "cp1258" | "windows-1258" | "x-cp1258" => Some("windows-1258"),
        "x-mac-cyrillic" | "x-mac-ukrainian" => Some("x-mac-cyrillic"),
        "chinese" | "csgb2312" | "csiso58gb231280" | "gb2312" | "gb_2312" | "gb_2312-80"
        | "gbk" | "iso-ir-58" | "x-gbk" => Some("gbk"),
        "gb18030" => Some("gb18030"),
        "big5" | "big5-hkscs" | "cn-big5" | "csbig5" | "x-x-big5" => Some("big5"),
        "cseucpkdfmtjapanese" | "euc-jp" | "x-euc-jp" => Some("euc-jp"),
        "csiso2022jp" | "iso-2022-jp" => Some("iso-2022-jp"),
        "csshiftjis" | "ms932" | "ms_kanji" | "shift-jis" | "shift_jis" | "sjis"
        | "windows-31j" | "x-sjis" => Some("shift_jis"),
        "cseuckr" | "csksc56011987" | "euc-kr" | "iso-ir-149" | "korean" | "ks_c_5601-1987"
        | "ks_c_5601-1989" | "ksc5601" | "ksc_5601" | "windows-949" => Some("euc-kr"),
        "unicodefffe" | "utf-16be" => Some("utf-16be"),
        "csunicode" | "iso-10646-ucs-2" | "ucs-2" | "unicode" | "unicodefeff" | "utf-16"
        | "utf-16le" => Some("utf-16le"),
        "x-user-defined" => Some("x-user-defined"),
        _ => None,
    }
}

/// Parses MIME type and optional charset from an HTTP `Content-Type` header
/// (`ZenContainerFetch.fetchWithContainer`).
pub fn parse_content_type(content_type: &str) -> ContentTypeInfo {
    let mime_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let charset = extract_header_charset(content_type).map(str::to_owned);
    ContentTypeInfo { mime_type, charset }
}

fn extract_header_charset(content_type: &str) -> Option<&str> {
    let bytes = content_type.as_bytes();
    let needle = b"charset=";
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if bytes[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            let mut j = i + needle.len();
            while j < bytes.len() && matches!(bytes[j], b'"' | b'\'' | b' ') {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && !matches!(bytes[j], b';' | b'"' | b'\'' | b' ') {
                j += 1;
            }
            if j > start {
                return Some(&content_type[start..j]);
            }
        }
        i += 1;
    }
    None
}

fn is_charset_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_js_whitespace(c: char) -> bool {
    c.is_whitespace()
}

fn skip_js_ws(s: &str, idx: usize) -> usize {
    for (offset, ch) in s[idx..].char_indices() {
        if !is_js_whitespace(ch) {
            return idx + offset;
        }
    }
    s.len()
}

fn match_meta_charset(head: &str) -> Option<&str> {
    // Matches /<meta\s+charset\s*=\s*["']?([a-z0-9_-]+)/i
    let bytes = head.as_bytes();
    let mut i = 0;
    while i + 5 <= bytes.len() {
        if bytes[i..i + 5].eq_ignore_ascii_case(b"<meta") {
            let after_meta = skip_js_ws(head, i + 5);
            if after_meta == i + 5 {
                i += 1;
                continue;
            }
            if bytes[after_meta..].len() >= 7
                && bytes[after_meta..after_meta + 7].eq_ignore_ascii_case(b"charset")
            {
                let mut pos = skip_js_ws(head, after_meta + 7);
                if pos < bytes.len() && bytes[pos] == b'=' {
                    pos = skip_js_ws(head, pos + 1);
                    if pos < bytes.len() && matches!(bytes[pos], b'"' | b'\'') {
                        pos += 1;
                    }
                    let start = pos;
                    while pos < bytes.len() && is_charset_token_byte(bytes[pos]) {
                        pos += 1;
                    }
                    if pos > start {
                        return Some(&head[start..pos]);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn match_meta_http_equiv_charset(head: &str) -> Option<&str> {
    // Matches /<meta\s+http-equiv\s*=\s*["']?content-type["']?[^>]*content\s*=\s*["'][^"']*charset\s*=\s*([a-z0-9_-]+)/i
    let bytes = head.as_bytes();
    let mut i = 0;
    while i + 5 <= bytes.len() {
        if bytes[i..i + 5].eq_ignore_ascii_case(b"<meta") {
            let after_meta = skip_js_ws(head, i + 5);
            if after_meta == i + 5 {
                i += 1;
                continue;
            }
            if bytes[after_meta..].len() >= 10
                && bytes[after_meta..after_meta + 10].eq_ignore_ascii_case(b"http-equiv")
            {
                let mut pos = skip_js_ws(head, after_meta + 10);
                if pos >= bytes.len() || bytes[pos] != b'=' {
                    i += 1;
                    continue;
                }
                pos = skip_js_ws(head, pos + 1);
                if pos < bytes.len() && matches!(bytes[pos], b'"' | b'\'') {
                    pos += 1;
                }
                if bytes[pos..].len() < 12
                    || !bytes[pos..pos + 12].eq_ignore_ascii_case(b"content-type")
                {
                    i += 1;
                    continue;
                }
                pos += 12;
                if pos < bytes.len() && matches!(bytes[pos], b'"' | b'\'') {
                    pos += 1;
                }
                // Scan until '>' looking for content=...
                let tag_end = bytes[pos..]
                    .iter()
                    .position(|&b| b == b'>')
                    .map_or(bytes.len(), |off| pos + off);
                let mut j = pos;
                while j + 7 <= tag_end {
                    if bytes[j..j + 7].eq_ignore_ascii_case(b"content") {
                        let mut cpos = skip_js_ws(head, j + 7);
                        if cpos < tag_end && bytes[cpos] == b'=' {
                            cpos = skip_js_ws(head, cpos + 1);
                            if cpos < tag_end && matches!(bytes[cpos], b'"' | b'\'') {
                                cpos += 1;
                                // Match [^"']*charset\s*=\s*([a-z0-9_-]+)
                                let val_end = bytes[cpos..]
                                    .iter()
                                    .position(|&b| b == b'"' || b == b'\'')
                                    .map_or(bytes.len(), |off| cpos + off);
                                let mut k = cpos;
                                while k + 7 <= val_end {
                                    if bytes[k..k + 7].eq_ignore_ascii_case(b"charset") {
                                        let mut cs = skip_js_ws(head, k + 7);
                                        if cs < val_end && bytes[cs] == b'=' {
                                            cs = skip_js_ws(head, cs + 1);
                                            let start = cs;
                                            while cs < val_end && is_charset_token_byte(bytes[cs]) {
                                                cs += 1;
                                            }
                                            if cs > start {
                                                return Some(&head[start..cs]);
                                            }
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                    }
                    j += 1;
                }
            }
        }
        i += 1;
    }
    None
}

/// Sniffs effective charset using BOM, HTML meta tags, HTTP header, and UTF-8 fallback
/// (`ZenContainerFetch.sniffCharset`).
pub fn sniff_charset(bom: &[u8], head: &str, header_charset: Option<&str>) -> &'static str {
    if bom.len() >= 3 && bom[0] == 0xef && bom[1] == 0xbb && bom[2] == 0xbf {
        return "utf-8";
    }
    if bom.len() >= 2 {
        if bom[0] == 0xfe && bom[1] == 0xff {
            return "utf-16be";
        }
        if bom[0] == 0xff && bom[1] == 0xfe {
            return "utf-16le";
        }
    }

    if let Some(meta) = match_meta_charset(head).or_else(|| match_meta_http_equiv_charset(head))
        && let Some(norm) = normalize_encoding_label(meta)
    {
        return norm;
    }

    if let Some(header) = header_charset
        && !header.is_empty()
        && let Some(norm) = normalize_encoding_label(header)
    {
        return norm;
    }

    "utf-8"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_encoding_labels_and_rejects_replacement() {
        assert_eq!(normalize_encoding_label(" UTF8\t"), Some("utf-8"));
        assert_eq!(normalize_encoding_label("latin1"), Some("windows-1252"));
        assert_eq!(normalize_encoding_label("iso-8859-1"), Some("windows-1252"));
        assert_eq!(normalize_encoding_label("us-ascii"), Some("windows-1252"));
        assert_eq!(normalize_encoding_label("sjis"), Some("shift_jis"));
        assert_eq!(normalize_encoding_label("gb2312"), Some("gbk"));
        assert_eq!(normalize_encoding_label("utf-16"), Some("utf-16le"));
        assert_eq!(
            normalize_encoding_label("x-user-defined"),
            Some("x-user-defined")
        );
        assert_eq!(normalize_encoding_label("iso-2022-kr"), None);
        assert_eq!(normalize_encoding_label("hz-gb-2312"), None);
        assert_eq!(normalize_encoding_label("replacement"), None);
        assert_eq!(normalize_encoding_label("   "), None);
        assert_eq!(normalize_encoding_label("bogus"), None);
    }

    #[test]
    fn parses_content_type_and_sniffs_charset() {
        assert_eq!(
            parse_content_type("Text/HTML; Charset=\"ISO-8859-1\""),
            ContentTypeInfo {
                mime_type: "text/html".to_owned(),
                charset: Some("ISO-8859-1".to_owned()),
            }
        );
        assert_eq!(
            parse_content_type("application/json; charset= 'utf-8' ; boundary=x"),
            ContentTypeInfo {
                mime_type: "application/json".to_owned(),
                charset: Some("utf-8".to_owned()),
            }
        );

        // BOM overrides meta and header.
        assert_eq!(
            sniff_charset(
                &[0xfe, 0xff],
                r#"<meta charset="latin1">"#,
                Some("shift_jis")
            ),
            "utf-16be"
        );
        assert_eq!(
            sniff_charset(&[0xff, 0xfe], r#"<meta charset="utf-8">"#, None),
            "utf-16le"
        );
        assert_eq!(
            sniff_charset(&[0xef, 0xbb, 0xbf], r#"<meta charset="latin1">"#, None),
            "utf-8"
        );

        // Meta tags override header.
        assert_eq!(
            sniff_charset(&[], r#"<html><META CHARSET = shift_jis>"#, Some("utf-8")),
            "shift_jis"
        );
        assert_eq!(
            sniff_charset(
                &[],
                r#"<meta http-equiv="Content-Type" content="text/html; charset=ISO-8859-1">"#,
                Some("utf-8")
            ),
            "windows-1252"
        );

        // Invalid meta falls through to header; invalid header falls through to utf-8.
        assert_eq!(
            sniff_charset(&[], r#"<meta charset="nope">"#, Some("euc-jp")),
            "euc-jp"
        );
        assert_eq!(
            sniff_charset(&[], r#"<meta charset="nope">"#, Some("invalid")),
            "utf-8"
        );
    }
}
