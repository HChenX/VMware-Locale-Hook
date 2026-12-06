use std::collections::BTreeMap;
use std::fmt::Write as _;

use thiserror::Error;

/// Errors produced while parsing a VMware `.vmsg` catalog.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VmsgError {
    #[error("invalid UTF-8 in message catalog")]
    Utf8,
    #[error("syntax error at line {line}: {message}")]
    Syntax { line: usize, message: String },
    #[error("duplicate key \"{key}\" at line {line}")]
    Duplicate { key: String, line: usize },
}

/// A VMware message catalog: an ordered map of message key to translated text.
///
/// The on-disk format is a UTF-8, CRLF-separated list of `key = "value"`
/// lines, sorted by key. Byte values that cannot appear literally in a value
/// are written as `|HH` escapes (for example `|0A` for a newline and
/// `|22` for a double quote).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vmsg {
    entries: BTreeMap<String, String>,
}

impl Vmsg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) -> Option<String> {
        self.entries.insert(key.into(), value.into())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Parse a catalog from raw bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, VmsgError> {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let text = std::str::from_utf8(bytes).map_err(|_| VmsgError::Utf8)?;
        let mut catalog = Vmsg::default();

        for (index, raw_line) in text.split('\n').enumerate() {
            let line_no = index + 1;
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if line.trim().is_empty() {
                continue;
            }
            if line.starts_with(".encoding") {
                continue;
            }
            let (key, raw_value) = parse_line(line).map_err(|message| VmsgError::Syntax {
                line: line_no,
                message,
            })?;
            let value = decode_value(raw_value).map_err(|()| VmsgError::Syntax {
                line: line_no,
                message: "invalid escape sequence or non-UTF-8 value".to_string(),
            })?;
            if catalog.entries.insert(key.clone(), value).is_some() {
                return Err(VmsgError::Duplicate { key, line: line_no });
            }
        }
        Ok(catalog)
    }

    /// Serialize the catalog back to the canonical VMware format.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = String::with_capacity(self.entries.len() * 96);
        for (key, value) in &self.entries {
            out.push_str(key);
            out.push_str(" = \"");
            out.push_str(&encode_value(value));
            out.push_str("\"\r\n");
        }
        out.into_bytes()
    }
}

fn parse_line(line: &str) -> Result<(String, &str), String> {
    let separator = line
        .find(" = \"")
        .ok_or_else(|| "expected `key = \"value\"`".to_string())?;
    let key = &line[..separator];
    if key.is_empty() || !key.bytes().all(is_key_byte) {
        return Err(format!("invalid message key {:?}", key));
    }
    let rest = &line[separator + 4..];
    if !rest.ends_with('"') {
        return Err(format!("missing closing quote for key {:?}", key));
    }
    let raw_value = &rest[..rest.len() - 1];
    if raw_value.contains('"') {
        return Err(format!(
            "unescaped double quote in value for key {:?}; use |22 instead",
            key
        ));
    }
    Ok((key.to_string(), raw_value))
}

fn is_key_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Decode `|HH` escapes. A lone `|` or one that is not followed by exactly
/// two hexadecimal digits is preserved literally, matching the tolerant
/// behaviour of VMware's dictionary parser.
pub(crate) fn decode_value(raw: &str) -> Result<String, ()> {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'|' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(byte);
        index += 1;
    }
    String::from_utf8(out).map_err(|_| ())
}

/// Encode a value using the canonical escape set: quote, pipe, CR/LF and
/// other ASCII control characters are escaped; all other characters
/// (including UTF-8 text) are written verbatim.
pub fn encode_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("|22"),
            '|' => out.push_str("|7C"),
            '\n' => out.push_str("|0A"),
            '\r' => out.push_str("|0D"),
            '\t' => out.push_str("|09"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                let _ = write!(out, "|{:02X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_serializes_round_trip() {
        let source =
            "button.abort = \"Cancelar\"\r\nmsg.test = \"line1|0Aline2 |22q|22 |7C pipe\"\r\n";
        let catalog = Vmsg::parse(source.as_bytes()).unwrap();
        assert_eq!(catalog.get("button.abort"), Some("Cancelar"));
        assert_eq!(catalog.get("msg.test"), Some("line1\nline2 \"q\" | pipe"));
        let encoded = catalog.to_bytes();
        let reparsed = Vmsg::parse(&encoded).unwrap();
        assert_eq!(catalog, reparsed);
    }

    #[test]
    fn tolerant_of_lone_pipe_and_encoding_header() {
        let source = ".encoding = \"UTF-8\"\r\na = \"x|%0A y|Z\"\r\n";
        let catalog = Vmsg::parse(source.as_bytes()).unwrap();
        assert_eq!(catalog.get("a"), Some("x|%0A y|Z"));
    }

    #[test]
    fn rejects_unescaped_quote_and_duplicates() {
        assert!(Vmsg::parse(b"a = \"x\"y\"\r\n").is_err());
        assert!(matches!(
            Vmsg::parse(b"a = \"1\"\r\na = \"2\"\r\n"),
            Err(VmsgError::Duplicate { .. })
        ));
    }

    #[test]
    fn keys_are_sorted_on_output() {
        let mut catalog = Vmsg::new();
        catalog.insert("z.key", "z");
        catalog.insert("a.key", "a");
        let text = String::from_utf8(catalog.to_bytes()).unwrap();
        assert!(text.starts_with("a.key = "));
    }
}
