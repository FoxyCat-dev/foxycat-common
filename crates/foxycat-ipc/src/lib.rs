//! Runtime-agnostic IPC protocol, codec, and server for FoxyCat.
//!
//! Implements the IPC parts of `SPEC-COMMON-001` (FR-COMMON-008..FR-COMMON-014,
//! NFR-COMMON-001..002): protocol v1 message types, 4-byte big-endian
//! length-prefixed JSON framing over `std::io`, session-local socket path
//! helpers, and a robust blocking server engine.

pub mod codec;
pub mod protocol;
pub mod server;
pub mod transport;

pub use codec::{
    EncodeError, FrameReadError, MAX_FRAME_SIZE, MessageReadError, MessageWriteError,
    decode_payload, encode_frame, encode_payload, read_frame, read_message, write_frame,
    write_message,
};
pub use protocol::{
    ClientMessage, Command, OutputInfo, PROTOCOL_VERSION, Response, ResponseError, ServerMessage,
    Snapshot, ToplevelInfo, WorkspaceInfo, error_codes,
};
pub use server::{
    BindError, IpcServer, RequestHandler, SERVER_VERSION, ServerConfig, ServerHandle,
};
pub use transport::{RuntimeDirError, runtime_dir_from_env, socket_path};
