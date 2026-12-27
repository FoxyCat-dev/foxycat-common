//! `text/uri-list` helpers for external Wayland drag-and-drop
//! (`SPEC-FILES-001` FR-FILES-020).
//!
//! iced_exwlshell 0.21.4 does not wire `wl_data_device` DnD events in its event
//! loop (see ADR-0010), so the thin FoxyCat DnD layer in `foxycat-ui` uses these
//! URI-list encoding/decoding routines for drag sources (outgoing files) and
//! drop destinations (incoming files). Encoding percent-encodes every path byte
//! except RFC 3986 unreserved characters and `/`; the result is therefore ASCII
//! and supports non-UTF-8 Unix paths on decode.

use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// MIME type for URI lists (RFC 2483).
pub const URI_LIST_MIME: &str = "text/uri-list";

/// Errors from parsing or encoding a URI for DnD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DndUriError {
    /// A URI scheme other than `file` (for example `https`).
    UnsupportedScheme(String),
    /// Malformed or unsupported URI.
    Invalid(String),
}

impl fmt::Display for DndUriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DndUriError::UnsupportedScheme(uri) => {
                write!(
                    f,
                    "unsupported URI scheme (only file:// is accepted): {uri}"
                )
            }
            DndUriError::Invalid(message) => write!(f, "invalid URI: {message}"),
        }
    }
}

impl std::error::Error for DndUriError {}

/// Converts an absolute path into a percent-encoded `file://` URI.
pub fn file_uri_from_path(path: &Path) -> Result<String, DndUriError> {
    let bytes = path.as_os_str().as_bytes();
    if !path.is_absolute() || bytes.is_empty() {
        return Err(DndUriError::Invalid(
            "file URI path must be absolute and non-empty".to_owned(),
        ));
    }
    let mut uri = String::with_capacity("file://".len() + bytes.len() * 3);
    uri.push_str("file://");
    for &byte in bytes {
        if byte == b'/' || is_unreserved(byte) {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(HEX[(byte >> 4) as usize]);
            uri.push(HEX[(byte & 0x0F) as usize]);
        }
    }
    Ok(uri)
}

/// Parses a `file://` URI (empty authority or `localhost`, absolute path,
/// percent-decoded) into a local [`PathBuf`]. Non-`file` schemes return
/// [`DndUriError::UnsupportedScheme`].
pub fn path_from_uri(uri: &str) -> Result<PathBuf, DndUriError> {
    let Some(rest) = uri.strip_prefix("file://") else {
        return Err(DndUriError::UnsupportedScheme(uri.to_owned()));
    };

    let path_part: String = if rest.starts_with('/') {
        rest.to_owned()
    } else if let Some(after_localhost) = rest.strip_prefix("localhost/") {
        format!("/{after_localhost}")
    } else if rest == "localhost" {
        return Err(DndUriError::Invalid("missing path".to_owned()));
    } else {
        return Err(DndUriError::Invalid(format!(
            "unsupported file URI authority: {uri}"
        )));
    };

    let raw = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        match raw[index] {
            b'%' => {
                if index + 2 >= raw.len() {
                    return Err(DndUriError::Invalid(
                        "truncated percent-encoding".to_owned(),
                    ));
                }
                let high = hex_value(raw[index + 1])
                    .ok_or_else(|| DndUriError::Invalid("invalid percent-encoding".to_owned()))?;
                let low = hex_value(raw[index + 2])
                    .ok_or_else(|| DndUriError::Invalid("invalid percent-encoding".to_owned()))?;
                let byte = (high << 4) | low;
                if byte == 0 {
                    return Err(DndUriError::Invalid("NUL byte in path".to_owned()));
                }
                decoded.push(byte);
                index += 3;
            }
            byte => {
                if byte == 0 {
                    return Err(DndUriError::Invalid("NUL byte in path".to_owned()));
                }
                decoded.push(byte);
                index += 1;
            }
        }
    }

    if decoded.first() != Some(&b'/') {
        return Err(DndUriError::Invalid(
            "file URI path must be absolute".to_owned(),
        ));
    }
    Ok(PathBuf::from(OsString::from_vec(decoded)))
}

/// Encodes paths as a CRLF-separated `text/uri-list` payload for a drag source.
/// Empty input produces an empty string.
pub fn encode_uri_list<'a>(
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<String, DndUriError> {
    let mut output = String::new();
    for path in paths {
        output.push_str(&file_uri_from_path(path)?);
        output.push_str("\r\n");
    }
    Ok(output)
}

/// Parses a `text/uri-list` payload into local file paths.
///
/// Returns `(paths, errors)`; empty lines and `#` comment lines (RFC 2483) are
/// ignored, valid `file://` URIs are collected in order, and other lines are
/// reported as errors (for example unsupported schemes) so callers can emit
/// diagnostics and continue.
pub fn parse_uri_list(payload: &str) -> (Vec<PathBuf>, Vec<DndUriError>) {
    let mut paths = Vec::new();
    let mut errors = Vec::new();
    for raw_line in payload.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match path_from_uri(line) {
            Ok(path) => paths.push(path),
            Err(error) => errors.push(error),
        }
    }
    (paths, errors)
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

const HEX: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_plain_and_special_paths() {
        let plain = Path::new("/home/alice/notes.txt");
        let uri = file_uri_from_path(plain).unwrap();
        assert_eq!(uri, "file:///home/alice/notes.txt");
        assert_eq!(path_from_uri(&uri).unwrap(), plain);

        let tricky = Path::new("/tmp/a file/日本語 (1)/50%?#.txt");
        let uri = file_uri_from_path(tricky).unwrap();
        assert!(uri.starts_with("file:///tmp/a%20file/"));
        assert!(!uri.contains(' '));
        assert!(uri.is_ascii());
        assert_eq!(path_from_uri(&uri).unwrap(), tricky);

        let root = Path::new("/");
        assert_eq!(file_uri_from_path(root).unwrap(), "file:///");
        assert_eq!(path_from_uri("file:///").unwrap(), root);
    }

    #[test]
    fn localhost_authority_and_non_utf8_bytes_are_supported() {
        assert_eq!(
            path_from_uri("file://localhost/tmp/x").unwrap(),
            Path::new("/tmp/x")
        );

        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let non_utf8 = Path::new(OsStr::from_bytes(b"/tmp/caf\xe9.txt"));
        let uri = file_uri_from_path(non_utf8).unwrap();
        assert_eq!(uri, "file:///tmp/caf%E9.txt");
        assert_eq!(path_from_uri(&uri).unwrap(), non_utf8);
    }

    #[test]
    fn rejects_relative_paths_bad_uris_and_other_schemes() {
        assert!(matches!(
            file_uri_from_path(Path::new("relative/path")),
            Err(DndUriError::Invalid(_))
        ));
        assert!(matches!(
            file_uri_from_path(Path::new("")),
            Err(DndUriError::Invalid(_))
        ));

        assert_eq!(
            path_from_uri("https://example.org/a"),
            Err(DndUriError::UnsupportedScheme(
                "https://example.org/a".to_owned()
            ))
        );
        for bad in [
            "file://remotehost/tmp/x",
            "file://localhost",
            "file:///tmp/%",
            "file:///tmp/%2",
            "file:///tmp/%GG",
            "file:///tmp/%00",
        ] {
            assert!(
                matches!(path_from_uri(bad), Err(DndUriError::Invalid(_))),
                "{bad} should be invalid"
            );
        }
        // Percent-decoded NUL is rejected.
        assert!(matches!(
            path_from_uri("file:///tmp/a%00b"),
            Err(DndUriError::Invalid(_))
        ));
        // Lowercase hex works.
        assert_eq!(
            path_from_uri("file:///tmp/a%20b").unwrap(),
            Path::new("/tmp/a b")
        );
    }

    #[test]
    fn uri_list_round_trip_comments_and_errors() {
        let paths = [
            PathBuf::from("/home/alice/a b.txt"),
            PathBuf::from("/home/alice/日本語.txt"),
        ];
        let encoded = encode_uri_list(paths.iter().map(PathBuf::as_path)).unwrap();
        assert_eq!(encoded.matches("\r\n").count(), 2);
        assert!(encoded.ends_with("\r\n"));
        let (decoded, errors) = parse_uri_list(&encoded);
        assert!(errors.is_empty());
        assert_eq!(decoded, paths);

        let mixed = "# comment\r\n\r\nfile:///tmp/one\r\nhttps://example.org\r\nfile:///tmp/two\r\nfile:///tmp/%GG\r\n";
        let (decoded, errors) = parse_uri_list(mixed);
        assert_eq!(
            decoded,
            vec![PathBuf::from("/tmp/one"), PathBuf::from("/tmp/two")]
        );
        assert_eq!(errors.len(), 2);
        assert!(matches!(errors[0], DndUriError::UnsupportedScheme(_)));
        assert!(matches!(errors[1], DndUriError::Invalid(_)));

        assert_eq!(encode_uri_list(std::iter::empty::<&Path>()).unwrap(), "");
        let (decoded, errors) = parse_uri_list("");
        assert!(decoded.is_empty() && errors.is_empty());
    }
}
