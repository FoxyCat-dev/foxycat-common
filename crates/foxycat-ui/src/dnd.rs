//! `text/uri-list` helpers and the live `wl_data_device` drag-and-drop
//! transport for external Wayland DnD (`SPEC-FILES-001` FR-FILES-020).
//!
//! iced_exwlshell 0.21.4 does not wire `wl_data_device` DnD events in its event
//! loop (see ADR-0010), so the thin FoxyCat layer in `foxycat-ui` shares the
//! `iced_exwlshell` Wayland connection through a dedicated worker queue/thread
//! ([`DndClient`], [`DndEvent`]) and uses these URI-list encoding/decoding
//! routines for drag sources (outgoing files) and drop destinations (incoming
//! files). Encoding percent-encodes every path byte except RFC 3986 unreserved
//! characters and `/`; the result is therefore ASCII and supports non-UTF-8
//! Unix paths on decode.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver as CommandReceiver, Sender as CommandSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use iced::Subscription;
use iced::futures::channel::mpsc::{UnboundedSender, unbounded};
use iced::futures::{StreamExt, stream::BoxStream};
use rustix::pipe::{PipeFlags, pipe_with};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_callback::WlCallback;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{
    Connection, Dispatch, DispatchError, Proxy, QueueHandle, WEnum, event_created_child,
};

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

/// Events emitted by the external Wayland drag-and-drop transport.
#[derive(Debug, Clone, PartialEq)]
pub enum DndEvent {
    /// Drag source: the target accepted or cleared the offered MIME type.
    SourceTarget { mime_type: Option<String> },
    /// Drag source finished (successful drop or cancellation).
    SourceFinished { dropped: bool, action: String },
    /// Drop destination: an external drag entered our surface.
    Enter {
        x: f32,
        y: f32,
        accepted: bool,
        has_uri_list: bool,
        actions: String,
    },
    /// Drop destination: pointer moved while the drag is active.
    Motion { x: f32, y: f32 },
    /// Drop destination: the external drag left our surface.
    Leave,
    /// Drop destination: a `text/uri-list` payload was received after drop.
    Drop {
        x: f32,
        y: f32,
        payload: String,
        actions: String,
    },
    /// Transport error (binding failure, unavailable serial, malformed FD).
    Error(String),
}

#[derive(Debug, Clone)]
enum DndCommand {
    StartDrag { payload: String },
    CancelDrag,
}

#[derive(Default)]
struct WakeState {
    connection: Option<Connection>,
    qhandle: Option<QueueHandle<DndWorker>>,
}

struct DndInner {
    command_tx: CommandSender<DndCommand>,
    command_rx: Mutex<Option<CommandReceiver<DndCommand>>>,
    wake: Arc<Mutex<WakeState>>,
}

/// Handle for the live Wayland `wl_data_device` drag-and-drop transport.
///
/// The handle sends commands to a background worker on the same Wayland
/// connection as `iced_exwlshell` (sharing the connection via its public
/// accessor) and exposes a [`Subscription`] of [`DndEvent`]s for an iced app.
#[derive(Clone)]
pub struct DndClient {
    inner: Arc<DndInner>,
}

impl Default for DndClient {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for DndClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DndClient")
            .field("inner", &Arc::as_ptr(&self.inner))
            .finish()
    }
}

impl PartialEq for DndClient {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for DndClient {}

impl Hash for DndClient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.inner) as usize).hash(state);
    }
}

impl DndClient {
    pub fn new() -> Self {
        let (command_tx, command_rx) = std::sync::mpsc::channel();
        Self {
            inner: Arc::new(DndInner {
                command_tx,
                command_rx: Mutex::new(Some(command_rx)),
                wake: Arc::new(Mutex::new(WakeState::default())),
            }),
        }
    }

    /// iced subscription that owns the background Wayland DnD worker.
    pub fn subscription(&self) -> Subscription<DndEvent> {
        Subscription::run_with(self.clone(), dnd_event_stream)
    }

    /// Starts a `text/uri-list` copy-only drag source with the given payload.
    pub fn start_drag(&self, payload: String) -> Result<(), String> {
        self.send_command(DndCommand::StartDrag { payload })
    }

    /// Cancels the active external drag source, if any.
    pub fn cancel_drag(&self) -> Result<(), String> {
        self.send_command(DndCommand::CancelDrag)
    }

    fn send_command(&self, command: DndCommand) -> Result<(), String> {
        self.inner
            .command_tx
            .send(command)
            .map_err(|_| "external drag-and-drop worker is unavailable".to_owned())?;
        let wake = self
            .inner
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let (Some(connection), Some(qhandle)) = (&wake.connection, &wake.qhandle) {
            let _ = connection.display().sync(qhandle, ());
            let _ = connection.flush();
        }
        Ok(())
    }
}

fn dnd_event_stream(client: &DndClient) -> BoxStream<'static, DndEvent> {
    let (event_tx, event_rx) = unbounded::<DndEvent>();
    let command_rx = client
        .inner
        .command_rx
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let wake = client.inner.wake.clone();
    let error_tx = event_tx.clone();
    let connection = std::panic::catch_unwind(crate::shell::get_wlconnection);
    match connection {
        Ok(connection) => {
            let spawn = thread::Builder::new()
                .name("foxycat-ui-dnd".into())
                .spawn(move || {
                    if let Err(error) =
                        run_dnd_worker(connection, event_tx.clone(), command_rx, wake)
                    {
                        let _ = event_tx.unbounded_send(DndEvent::Error(error));
                    }
                });
            if let Err(error) = spawn {
                let _ = error_tx.unbounded_send(DndEvent::Error(format!(
                    "failed to start external drag-and-drop worker: {error}"
                )));
            }
        }
        Err(_) => {
            let _ = error_tx.unbounded_send(DndEvent::Error(
                "Wayland connection is not ready for drag-and-drop".to_owned(),
            ));
        }
    }
    iced::futures::stream::unfold(event_rx, |mut rx| async move {
        rx.next().await.map(|event| (event, rx))
    })
    .boxed()
}

#[derive(Debug, Clone, Default)]
struct OfferData {
    inner: Arc<Mutex<OfferState>>,
}

#[derive(Debug, Default)]
struct OfferState {
    mime_types: Vec<String>,
    source_actions: Option<DndAction>,
    action: Option<DndAction>,
}

struct ActiveDrag {
    source: WlDataSource,
    payload: String,
    dropped: bool,
    action: Option<DndAction>,
}

struct CurrentOffer {
    offer: WlDataOffer,
    x: f32,
    y: f32,
    accepted: bool,
    actions: String,
    dropped: bool,
}

struct DndWorker {
    event_tx: UnboundedSender<DndEvent>,
    command_rx: CommandReceiver<DndCommand>,
    data_device_manager: WlDataDeviceManager,
    data_device: WlDataDevice,
    origin_surface: WlSurface,
    pointer_down_serial: Option<u32>,
    active_drag: Option<ActiveDrag>,
    current_offer: Option<CurrentOffer>,
}

impl DndWorker {
    fn emit(&self, event: DndEvent) {
        let _ = self.event_tx.unbounded_send(event);
    }

    fn handle_commands(&mut self, qh: &QueueHandle<Self>) {
        while let Ok(command) = self.command_rx.try_recv() {
            match command {
                DndCommand::StartDrag { payload } => self.start_drag(qh, payload),
                DndCommand::CancelDrag => self.cancel_drag(),
            }
        }
    }

    fn start_drag(&mut self, qh: &QueueHandle<Self>, payload: String) {
        if self.active_drag.is_some() {
            self.emit(DndEvent::Error(
                "external drag-and-drop is already active".to_owned(),
            ));
            return;
        }
        let Some(serial) = self.pointer_down_serial else {
            self.emit(DndEvent::Error(
                "no pointer press serial is available for external drag".to_owned(),
            ));
            return;
        };
        if payload.is_empty() {
            self.emit(DndEvent::Error("external drag payload is empty".to_owned()));
            return;
        }
        let source = self.data_device_manager.create_data_source(qh, ());
        source.offer(URI_LIST_MIME.to_owned());
        if source.version() >= 3 {
            source.set_actions(DndAction::Copy);
        }
        self.data_device
            .start_drag(Some(&source), &self.origin_surface, None, serial);
        self.active_drag = Some(ActiveDrag {
            source,
            payload,
            dropped: false,
            action: None,
        });
    }

    fn cancel_drag(&mut self) {
        if let Some(active) = self.active_drag.take() {
            active.source.destroy();
            self.emit(DndEvent::SourceFinished {
                dropped: false,
                action: "none".to_owned(),
            });
        }
    }

    fn active_drag_matches(&self, source: &WlDataSource) -> bool {
        self.active_drag
            .as_ref()
            .is_some_and(|drag| drag.source.id() == source.id())
    }

    fn take_drag(&mut self, source: &WlDataSource) -> Option<ActiveDrag> {
        if self.active_drag_matches(source) {
            self.active_drag.take()
        } else {
            None
        }
    }
}

fn run_dnd_worker(
    connection: Connection,
    event_tx: UnboundedSender<DndEvent>,
    command_rx: Option<CommandReceiver<DndCommand>>,
    wake: Arc<Mutex<WakeState>>,
) -> Result<(), String> {
    let Some(command_rx) = command_rx else {
        return Err("external drag-and-drop worker was already started".to_owned());
    };
    let (globals, mut queue) =
        registry_queue_init::<DndWorker>(&connection).map_err(|error| error.to_string())?;
    let qh = queue.handle();
    let compositor = globals
        .bind::<WlCompositor, _, _>(&qh, 1..=4, ())
        .map_err(|error| format!("wl_compositor unavailable for DnD: {error}"))?;
    let manager = globals
        .bind::<WlDataDeviceManager, _, _>(&qh, 1..=3, ())
        .map_err(|error| format!("wl_data_device_manager unavailable for DnD: {error}"))?;
    let seat = globals
        .bind::<WlSeat, _, _>(&qh, 1..=7, ())
        .map_err(|error| format!("wl_seat unavailable for DnD: {error}"))?;
    let origin_surface = compositor.create_surface(&qh, ());
    let data_device = manager.get_data_device(&seat, &qh, ());
    let pointer = seat.get_pointer(&qh, ());
    {
        let mut wake = wake.lock().unwrap_or_else(PoisonError::into_inner);
        wake.connection = Some(connection.clone());
        wake.qhandle = Some(qh.clone());
    }
    let mut worker = DndWorker {
        event_tx,
        command_rx,
        data_device_manager: manager,
        data_device,
        origin_surface,
        pointer_down_serial: None,
        active_drag: None,
        current_offer: None,
    };
    let _ = &pointer;
    worker.handle_commands(&qh);
    let _ = queue.flush();
    loop {
        match queue.blocking_dispatch(&mut worker) {
            Ok(0) => thread::sleep(Duration::from_millis(4)),
            Ok(_) => {}
            Err(error) if is_would_block(&error) => {
                thread::sleep(Duration::from_millis(4));
            }
            Err(error) => {
                return Err(format!("external drag-and-drop event loop failed: {error}"));
            }
        }
        worker.handle_commands(&qh);
        if let Err(error) = queue.flush()
            && !matches!(&error, WaylandError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)
        {
            return Err(format!("external drag-and-drop flush failed: {error}"));
        }
    }
}

fn is_would_block(error: &DispatchError) -> bool {
    matches!(
        error,
        DispatchError::Backend(WaylandError::Io(io))
            if io.kind() == std::io::ErrorKind::WouldBlock
    )
}

fn dnd_action_label(action: DndAction) -> &'static str {
    if action.contains(DndAction::Copy) {
        "copy"
    } else if action.contains(DndAction::Move) {
        "move"
    } else if action.contains(DndAction::Ask) {
        "ask"
    } else {
        "none"
    }
}

fn source_actions_label(actions: Option<DndAction>) -> String {
    actions.map(dnd_action_label).unwrap_or("copy").to_owned()
}

impl Dispatch<WlRegistry, GlobalListContents> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlCallback, ()> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlCallback,
        _event: wayland_client::protocol::wl_callback::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlCompositor, ()> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlCompositor,
        _event: wayland_client::protocol::wl_compositor::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSurface, ()> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlSurface,
        _event: wayland_client::protocol::wl_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: wayland_client::protocol::wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataDeviceManager, ()> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlDataDeviceManager,
        _event: wayland_client::protocol::wl_data_device_manager::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlPointer, ()> for DndWorker {
    fn event(
        state: &mut Self,
        _proxy: &WlPointer,
        event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: button_state,
            ..
        } = event
        {
            match button_state {
                WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                    state.pointer_down_serial = Some(serial);
                }
                WEnum::Value(wl_pointer::ButtonState::Released) => {
                    state.pointer_down_serial = None;
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<WlDataOffer, OfferData> for DndWorker {
    fn event(
        _state: &mut Self,
        _proxy: &WlDataOffer,
        event: wl_data_offer::Event,
        data: &OfferData,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } => {
                data.inner
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .mime_types
                    .push(mime_type);
            }
            wl_data_offer::Event::SourceActions {
                source_actions: WEnum::Value(actions),
            } => {
                data.inner
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .source_actions = Some(actions);
            }
            wl_data_offer::Event::Action {
                dnd_action: WEnum::Value(action),
            } => {
                data.inner
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .action = Some(action);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, ()> for DndWorker {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Target { mime_type } => {
                if state.active_drag_matches(source) {
                    state.emit(DndEvent::SourceTarget { mime_type });
                }
            }
            wl_data_source::Event::Send { mime_type, fd } => {
                let payload = state
                    .active_drag
                    .as_ref()
                    .filter(|drag| drag.source.id() == source.id())
                    .map(|drag| drag.payload.clone());
                if let Some(payload) = payload
                    && mime_type == URI_LIST_MIME
                {
                    let _ = thread::Builder::new()
                        .name("foxycat-ui-dnd-send".into())
                        .spawn(move || {
                            let mut file = File::from(fd);
                            let _ = file.write_all(payload.as_bytes());
                        });
                }
            }
            wl_data_source::Event::Cancelled => {
                if let Some(active) = state.take_drag(source) {
                    active.source.destroy();
                    state.emit(DndEvent::SourceFinished {
                        dropped: false,
                        action: "none".to_owned(),
                    });
                }
            }
            wl_data_source::Event::DndDropPerformed => {
                if let Some(active) = state.active_drag.as_mut()
                    && active.source.id() == source.id()
                {
                    active.dropped = true;
                }
            }
            wl_data_source::Event::DndFinished => {
                if let Some(active) = state.take_drag(source) {
                    let action = active
                        .action
                        .map(dnd_action_label)
                        .unwrap_or(if active.dropped { "copy" } else { "none" })
                        .to_owned();
                    active.source.destroy();
                    state.emit(DndEvent::SourceFinished {
                        dropped: active.dropped,
                        action,
                    });
                }
            }
            wl_data_source::Event::Action { dnd_action } => {
                if let WEnum::Value(action) = dnd_action
                    && let Some(active) = state.active_drag.as_mut()
                    && active.source.id() == source.id()
                {
                    active.action = Some(action);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for DndWorker {
    event_created_child!(DndWorker, WlDataDevice, [
        0 => (WlDataOffer, OfferData::default())
    ]);

    fn event(
        state: &mut Self,
        _device: &WlDataDevice,
        event: wl_data_device::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { .. } => {}
            wl_data_device::Event::Enter {
                serial,
                surface: _surface,
                x,
                y,
                id,
            } => {
                if let Some(previous) = state.current_offer.take() {
                    previous.offer.destroy();
                }
                let Some(offer) = id else {
                    return;
                };
                let Some(data) = offer.data::<OfferData>() else {
                    offer.accept(serial, None);
                    return;
                };
                let (has_uri_list, source_actions) = {
                    let inner = data.inner.lock().unwrap_or_else(PoisonError::into_inner);
                    (
                        inner.mime_types.iter().any(|mime| mime == URI_LIST_MIME),
                        inner.source_actions,
                    )
                };
                let actions = source_actions_label(source_actions);
                let accepted = has_uri_list
                    && match source_actions {
                        None => true,
                        Some(actions) => actions.contains(DndAction::Copy),
                    };
                if accepted {
                    offer.accept(serial, Some(URI_LIST_MIME.to_owned()));
                    if offer.version() >= 3 {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                } else {
                    offer.accept(serial, None);
                }
                let x = x as f32;
                let y = y as f32;
                state.current_offer = Some(CurrentOffer {
                    offer,
                    x,
                    y,
                    accepted,
                    actions: actions.clone(),
                    dropped: false,
                });
                state.emit(DndEvent::Enter {
                    x,
                    y,
                    accepted,
                    has_uri_list,
                    actions,
                });
            }
            wl_data_device::Event::Leave => {
                if let Some(current) = state.current_offer.take() {
                    current.offer.destroy();
                    if current.accepted {
                        state.emit(DndEvent::Leave);
                    }
                }
            }
            wl_data_device::Event::Motion { time: _, x, y } => {
                let position = if let Some(current) = state.current_offer.as_mut()
                    && current.accepted
                {
                    current.x = x as f32;
                    current.y = y as f32;
                    Some((current.x, current.y))
                } else {
                    None
                };
                if let Some((x, y)) = position {
                    state.emit(DndEvent::Motion { x, y });
                }
            }
            wl_data_device::Event::Drop => {
                let Some(current) = state.current_offer.as_mut() else {
                    return;
                };
                if !current.accepted || current.dropped {
                    return;
                }
                current.dropped = true;
                let offer = current.offer.clone();
                let x = current.x;
                let y = current.y;
                let actions = current.actions.clone();
                let Ok((read_fd, write_fd)) = pipe_with(PipeFlags::CLOEXEC) else {
                    state.emit(DndEvent::Error(
                        "failed to create pipe for external drop".to_owned(),
                    ));
                    return;
                };
                offer.receive(URI_LIST_MIME.to_owned(), write_fd.as_fd());
                drop(write_fd);
                if offer.version() >= 3 {
                    offer.finish();
                }
                let event_tx = state.event_tx.clone();
                let _ = thread::Builder::new()
                    .name("foxycat-ui-dnd-receive".into())
                    .spawn(move || {
                        let mut file = File::from(read_fd);
                        let mut bytes = Vec::new();
                        match file.read_to_end(&mut bytes) {
                            Ok(_) => {
                                let payload = String::from_utf8_lossy(&bytes).into_owned();
                                let _ = event_tx.unbounded_send(DndEvent::Drop {
                                    x,
                                    y,
                                    payload,
                                    actions,
                                });
                            }
                            Err(error) => {
                                let _ = event_tx.unbounded_send(DndEvent::Error(format!(
                                    "failed to read external drop payload: {error}"
                                )));
                            }
                        }
                    });
            }
            wl_data_device::Event::Selection { id: Some(offer) } => {
                offer.destroy();
            }
            _ => {}
        }
    }
}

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
    fn action_labels_prioritize_copy_and_default_legacy_sources() {
        assert_eq!(dnd_action_label(DndAction::Copy), "copy");
        assert_eq!(dnd_action_label(DndAction::Move), "move");
        assert_eq!(dnd_action_label(DndAction::Ask), "ask");
        assert_eq!(dnd_action_label(DndAction::None), "none");
        assert_eq!(dnd_action_label(DndAction::Copy | DndAction::Move), "copy");
        assert_eq!(source_actions_label(None), "copy");
        assert_eq!(
            source_actions_label(Some(DndAction::Copy | DndAction::Move)),
            "copy"
        );
        assert_eq!(source_actions_label(Some(DndAction::Move)), "move");
        assert_eq!(source_actions_label(Some(DndAction::None)), "none");
    }

    #[test]
    fn client_handles_compare_by_shared_state() {
        let first = DndClient::new();
        let clone = first.clone();
        let other = DndClient::new();
        assert_eq!(first, clone);
        assert_ne!(first, other);
        assert_eq!(format!("{first:?}"), format!("{clone:?}"));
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
