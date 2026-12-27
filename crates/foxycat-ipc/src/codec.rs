//! Runtime-agnostic framing and message codec for the FoxyCat IPC protocol.
//!
//! Frame format (`SPEC-COMMON-001` FR-COMMON-009): 4-byte big-endian
//! unsigned length followed by UTF-8 JSON. Maximum frame size is 1 MiB.
//! Everything here works over `std::io::{Read, Write}` and does not require
//! any async runtime.

use std::fmt;
use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Maximum accepted frame size (1 MiB).
pub const MAX_FRAME_SIZE: usize = 1024 * 1024;

/// Error while reading a frame from a stream.
#[derive(Debug)]
pub enum FrameReadError {
    /// Clean end-of-stream before any byte of the next frame.
    Eof,
    /// Underlying I/O error (including truncated frames and read timeouts).
    Io(io::Error),
    /// The length prefix exceeded [`MAX_FRAME_SIZE`]; the payload was not read.
    TooLarge(u32),
}

impl fmt::Display for FrameReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameReadError::Eof => f.write_str("connection closed"),
            FrameReadError::Io(error) => write!(f, "I/O error: {error}"),
            FrameReadError::TooLarge(length) => {
                write!(f, "frame length {length} exceeds maximum {MAX_FRAME_SIZE}")
            }
        }
    }
}

impl std::error::Error for FrameReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FrameReadError::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// Error while encoding a message into a frame.
#[derive(Debug)]
pub enum EncodeError {
    Json(serde_json::Error),
    TooLarge(usize),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EncodeError::Json(error) => write!(f, "JSON encoding failed: {error}"),
            EncodeError::TooLarge(length) => {
                write!(f, "frame length {length} exceeds maximum {MAX_FRAME_SIZE}")
            }
        }
    }
}

impl std::error::Error for EncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            EncodeError::Json(error) => Some(error),
            EncodeError::TooLarge(_) => None,
        }
    }
}

/// Error while reading and decoding a typed message.
#[derive(Debug)]
pub enum MessageReadError {
    Frame(FrameReadError),
    Json(serde_json::Error),
}

impl fmt::Display for MessageReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MessageReadError::Frame(error) => write!(f, "frame error: {error}"),
            MessageReadError::Json(error) => write!(f, "JSON decoding failed: {error}"),
        }
    }
}

impl std::error::Error for MessageReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MessageReadError::Frame(error) => Some(error),
            MessageReadError::Json(error) => Some(error),
        }
    }
}

/// Error while writing a typed message as a frame.
#[derive(Debug)]
pub enum MessageWriteError {
    Encode(EncodeError),
    Io(io::Error),
}

impl fmt::Display for MessageWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MessageWriteError::Encode(error) => write!(f, "encode error: {error}"),
            MessageWriteError::Io(error) => write!(f, "I/O error: {error}"),
        }
    }
}

impl std::error::Error for MessageWriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MessageWriteError::Encode(error) => Some(error),
            MessageWriteError::Io(error) => Some(error),
        }
    }
}

/// Serializes `message` to JSON payload bytes without framing.
pub fn encode_payload<T: Serialize>(message: &T) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(message)
}

/// Deserializes a JSON payload into `T` (unknown fields are ignored by the
/// protocol message types).
pub fn decode_payload<T: DeserializeOwned>(payload: &[u8]) -> Result<T, serde_json::Error> {
    serde_json::from_slice(payload)
}

/// Encodes a message into complete frame bytes (length prefix + JSON payload).
pub fn encode_frame<T: Serialize>(message: &T) -> Result<Vec<u8>, EncodeError> {
    let payload = encode_payload(message).map_err(EncodeError::Json)?;
    if payload.len() > MAX_FRAME_SIZE {
        return Err(EncodeError::TooLarge(payload.len()));
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Writes one frame with a 4-byte big-endian length prefix and payload.
///
/// Rejects payloads larger than [`MAX_FRAME_SIZE`] with
/// `io::ErrorKind::InvalidInput`.
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "frame length {} exceeds maximum {MAX_FRAME_SIZE}",
                payload.len()
            ),
        ));
    }
    let length = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame length overflow"))?;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(payload)?;
    Ok(())
}

/// Reads one frame payload. Returns [`FrameReadError::Eof`] on a clean EOF
/// before any byte of the next frame.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Vec<u8>, FrameReadError> {
    let mut header = [0_u8; 4];
    if !read_exact_or_eof(reader, &mut header, true).map_err(FrameReadError::Io)? {
        return Err(FrameReadError::Eof);
    }
    let length = u32::from_be_bytes(header);
    if length as usize > MAX_FRAME_SIZE {
        return Err(FrameReadError::TooLarge(length));
    }
    let mut payload = vec![0_u8; length as usize];
    if !payload.is_empty() {
        read_exact_or_eof(reader, &mut payload, false).map_err(FrameReadError::Io)?;
    }
    Ok(payload)
}

/// Writes a framed message. Does not flush.
pub fn write_message<W: Write, T: Serialize>(
    writer: &mut W,
    message: &T,
) -> Result<(), MessageWriteError> {
    let frame = encode_frame(message).map_err(MessageWriteError::Encode)?;
    writer.write_all(&frame).map_err(MessageWriteError::Io)
}

/// Reads and decodes one framed message. Returns `Ok(None)` on a clean EOF.
pub fn read_message<R: Read, T: DeserializeOwned>(
    reader: &mut R,
) -> Result<Option<T>, MessageReadError> {
    match read_frame(reader) {
        Ok(payload) => decode_payload(&payload)
            .map(Some)
            .map_err(MessageReadError::Json),
        Err(FrameReadError::Eof) => Ok(None),
        Err(error) => Err(MessageReadError::Frame(error)),
    }
}

fn read_exact_or_eof<R: Read>(
    reader: &mut R,
    buffer: &mut [u8],
    allow_clean_eof: bool,
) -> io::Result<bool> {
    let mut offset = 0;
    while offset < buffer.len() {
        match reader.read(&mut buffer[offset..]) {
            Ok(0) => {
                if offset == 0 && allow_clean_eof {
                    return Ok(false);
                }
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed in the middle of a frame",
                ));
            }
            Ok(read) => offset += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientMessage, Command, PROTOCOL_VERSION, ServerMessage};
    use std::io::Cursor;

    #[test]
    fn frame_length_prefix_is_big_endian() {
        let msg = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "test".into(),
            client_version: "0.1.0".into(),
        };
        let frame = encode_frame(&msg).unwrap();
        let payload = encode_payload(&msg).unwrap();
        assert_eq!(
            u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize,
            payload.len()
        );
        assert_eq!(&frame[4..], payload.as_slice());
    }

    #[test]
    fn read_frame_round_trip_and_eof_semantics() {
        let payload = br#"{"hello":"world"}"#;
        let mut bytes = Vec::new();
        write_frame(&mut bytes, payload).unwrap();
        bytes.extend_from_slice(&bytes.clone()); // two frames
        let mut cursor = Cursor::new(bytes);
        assert_eq!(read_frame(&mut cursor).unwrap(), payload);
        assert_eq!(read_frame(&mut cursor).unwrap(), payload);
        assert!(matches!(read_frame(&mut cursor), Err(FrameReadError::Eof)));
    }

    #[test]
    fn truncated_frame_is_io_error() {
        // Header promises 10 bytes, body has only 3.
        let mut cursor = Cursor::new(vec![0, 0, 0, 10, b'a', b'b', b'c']);
        match read_frame(&mut cursor) {
            Err(FrameReadError::Io(error)) => {
                assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn oversized_frame_is_rejected_before_body_read() {
        // Only a header is present; read_frame must reject without waiting for body.
        let mut cursor = Cursor::new(vec![0x00, 0x10, 0x00, 0x01]); // 1 MiB + 1
        match read_frame(&mut cursor) {
            Err(FrameReadError::TooLarge(length)) => {
                assert_eq!(length as usize, MAX_FRAME_SIZE + 1);
            }
            other => panic!("unexpected result: {other:?}"),
        }

        // Writing an oversized payload fails with InvalidInput.
        let huge = vec![0_u8; MAX_FRAME_SIZE + 1];
        let mut out = Vec::new();
        let error = write_frame(&mut out, &huge).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn valid_message_round_trip_and_clean_eof() {
        let msg = ClientMessage::Request {
            request_id: 4,
            command: Command::FocusToplevel { toplevel_id: 12 },
        };
        let mut bytes = Vec::new();
        write_message(&mut bytes, &msg).unwrap();
        let mut cursor = Cursor::new(bytes);
        let read: Option<ClientMessage> = read_message(&mut cursor).unwrap();
        assert_eq!(read, Some(msg));
        let eof: Option<ClientMessage> = read_message(&mut cursor).unwrap();
        assert_eq!(eof, None);
    }

    #[test]
    fn invalid_json_payload_reports_json_error() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, b"{not json").unwrap();
        let mut cursor = Cursor::new(bytes);
        let result: Result<Option<ServerMessage>, _> = read_message(&mut cursor);
        assert!(matches!(result, Err(MessageReadError::Json(_))));
    }
}
