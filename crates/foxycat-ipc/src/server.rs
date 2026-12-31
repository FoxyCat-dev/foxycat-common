//! Runtime-agnostic IPC server engine for the WM↔client protocol v1.
//!
//! `IpcServer` owns the Unix socket at `<runtime_dir>/foxycat/wm.sock` and runs
//! blocking accept/client threads (`std::thread`); the hot path is small and
//! per-connection state is isolated so a slow or malformed client cannot block
//! the server or other clients (`SPEC-COMMON-001` FR-COMMON-008..014).

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::codec::{FrameReadError, MAX_FRAME_SIZE, encode_frame, read_frame};
use crate::protocol::{
    ClientMessage, Command, OutputInfo, Response, ServerMessage, Snapshot, ToplevelInfo,
    WorkspaceInfo, error_codes,
};
use crate::transport::{
    RuntimeDirError, runtime_dir_from_env, runtime_subdir_name, socket_file_name,
};

/// Default handshake timeout (`hello` must arrive within this duration).
pub const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// Default maximum outgoing bytes queued per client (1 MiB, FR-COMMON-013).
pub const DEFAULT_MAX_OUTGOING_BYTES: usize = MAX_FRAME_SIZE;

/// Version string reported in `welcome.server_version`.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Server tuning knobs; defaults follow `SPEC-COMMON-001`.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Time allowed between accept and a valid `hello` message.
    pub handshake_timeout: Duration,
    /// Maximum outgoing frame bytes queued for one client before disconnect.
    pub max_outgoing_bytes: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            max_outgoing_bytes: DEFAULT_MAX_OUTGOING_BYTES,
        }
    }
}

/// Optional external request handler for `IpcServer`.
///
/// When installed, known client commands are forwarded to the handler instead
/// of the built-in canonical-state command logic. Handlers typically forward
/// the command to the compositor's event loop, update state and broadcast
/// events through a [`ServerHandle`], then return the final [`Response`].
/// `Command::Unknown` is always answered by the server with
/// `unknown_command` and never reaches the handler.
pub trait RequestHandler: Send + Sync + 'static {
    fn handle_request(&self, request_id: u64, command: Command) -> Response;
}

/// Errors from starting an [`IpcServer`].
#[derive(Debug)]
pub enum BindError {
    RuntimeDir(RuntimeDirError),
    AlreadyInUse(PathBuf),
    NotASocket(PathBuf),
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BindError::RuntimeDir(error) => write!(f, "runtime directory error: {error}"),
            BindError::AlreadyInUse(path) => {
                write!(f, "IPC socket is already in use: {}", path.display())
            }
            BindError::NotASocket(path) => {
                write!(f, "existing path is not a socket: {}", path.display())
            }
            BindError::Io {
                action,
                path,
                source,
            } => write!(f, "failed to {action} ({}): {source}", path.display()),
        }
    }
}

impl std::error::Error for BindError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BindError::RuntimeDir(error) => Some(error),
            BindError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<RuntimeDirError> for BindError {
    fn from(value: RuntimeDirError) -> Self {
        BindError::RuntimeDir(value)
    }
}

/// Running IPC server. Dropping it stops accepting, wakes/closes clients, and
/// removes the socket file.
pub struct IpcServer {
    socket_path: PathBuf,
    shared: Arc<ServerShared>,
    running: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl IpcServer {
    /// Starts the server in `<runtime_dir>/foxycat/wm.sock` with default config.
    pub fn bind(runtime_dir: &Path) -> Result<Self, BindError> {
        Self::bind_inner(runtime_dir, ServerConfig::default(), None)
    }

    /// Starts the server with explicit config.
    pub fn bind_with_config(runtime_dir: &Path, config: ServerConfig) -> Result<Self, BindError> {
        Self::bind_inner(runtime_dir, config, None)
    }

    /// Starts the server with default config and an external request handler
    /// that receives known client commands instead of the built-in handler.
    pub fn bind_with_handler(
        runtime_dir: &Path,
        handler: Arc<dyn RequestHandler>,
    ) -> Result<Self, BindError> {
        Self::bind_inner(runtime_dir, ServerConfig::default(), Some(handler))
    }

    /// Starts the server in `$XDG_RUNTIME_DIR` with an external request handler.
    pub fn bind_from_env_with_handler(handler: Arc<dyn RequestHandler>) -> Result<Self, BindError> {
        let runtime_dir = runtime_dir_from_env()?;
        Self::bind_with_handler(&runtime_dir, handler)
    }

    fn bind_inner(
        runtime_dir: &Path,
        config: ServerConfig,
        handler: Option<Arc<dyn RequestHandler>>,
    ) -> Result<Self, BindError> {
        match fs::metadata(runtime_dir) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(BindError::from(RuntimeDirError::NotDirectory(
                    runtime_dir.to_path_buf(),
                )));
            }
            Err(error) => {
                return Err(BindError::from(RuntimeDirError::Unusable {
                    path: runtime_dir.to_path_buf(),
                    reason: error.to_string(),
                }));
            }
        }

        let foxycat_dir = runtime_dir.join(runtime_subdir_name());
        match fs::symlink_metadata(&foxycat_dir) {
            Ok(metadata) => {
                if !metadata.file_type().is_dir() {
                    return Err(BindError::Io {
                        action: "verify runtime subdirectory",
                        path: foxycat_dir,
                        source: io::Error::new(ErrorKind::AlreadyExists, "not a directory"),
                    });
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&foxycat_dir)
                    .map_err(|source| BindError::Io {
                        action: "create runtime subdirectory",
                        path: foxycat_dir.clone(),
                        source,
                    })?;
            }
            Err(source) => {
                return Err(BindError::Io {
                    action: "inspect runtime subdirectory",
                    path: foxycat_dir,
                    source,
                });
            }
        }
        fs::set_permissions(&foxycat_dir, fs::Permissions::from_mode(0o700)).map_err(|source| {
            BindError::Io {
                action: "set runtime subdirectory permissions",
                path: foxycat_dir.clone(),
                source,
            }
        })?;

        let socket_path = foxycat_dir.join(socket_file_name());
        if let Ok(metadata) = fs::symlink_metadata(&socket_path) {
            if !metadata.file_type().is_socket() {
                return Err(BindError::NotASocket(socket_path));
            }
            match UnixStream::connect(&socket_path) {
                Ok(_) => return Err(BindError::AlreadyInUse(socket_path)),
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::ConnectionRefused | ErrorKind::NotFound
                    ) =>
                {
                    match fs::remove_file(&socket_path) {
                        Ok(()) => {}
                        Err(remove_error) if remove_error.kind() == ErrorKind::NotFound => {}
                        Err(remove_error) => {
                            return Err(BindError::Io {
                                action: "remove stale socket",
                                path: socket_path,
                                source: remove_error,
                            });
                        }
                    }
                }
                Err(error) => {
                    return Err(BindError::Io {
                        action: "probe existing socket",
                        path: socket_path,
                        source: error,
                    });
                }
            }
        }

        let listener = UnixListener::bind(&socket_path).map_err(|source| BindError::Io {
            action: "bind socket",
            path: socket_path.clone(),
            source,
        })?;
        if let Err(source) = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&socket_path);
            return Err(BindError::Io {
                action: "set socket permissions",
                path: socket_path,
                source,
            });
        }

        let shared = Arc::new(ServerShared::new(config.clone(), handler));
        let running = Arc::new(AtomicBool::new(true));
        let accept_shared = Arc::clone(&shared);
        let accept_running = Arc::clone(&running);
        let accept_thread = match thread::Builder::new()
            .name("foxycat-ipc-accept".to_owned())
            .spawn(move || accept_loop(listener, accept_shared, accept_running, config))
        {
            Ok(handle) => handle,
            Err(source) => {
                let _ = fs::remove_file(&socket_path);
                return Err(BindError::Io {
                    action: "spawn accept thread",
                    path: socket_path,
                    source,
                });
            }
        };

        Ok(Self {
            socket_path,
            shared,
            running,
            accept_thread: Some(accept_thread),
        })
    }

    /// Starts the server using `$XDG_RUNTIME_DIR` (no fallback location).
    pub fn bind_from_env() -> Result<Self, BindError> {
        Self::bind_from_env_with_config(ServerConfig::default())
    }

    /// Starts the server using `$XDG_RUNTIME_DIR` with explicit config.
    pub fn bind_from_env_with_config(config: ServerConfig) -> Result<Self, BindError> {
        let runtime_dir = runtime_dir_from_env()?;
        Self::bind_inner(&runtime_dir, config, None)
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Returns a cloneable handle for updating WM state and broadcasting events.
    pub fn handle(&self) -> ServerHandle {
        ServerHandle {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl fmt::Debug for IpcServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IpcServer")
            .field("socket_path", &self.socket_path)
            .finish_non_exhaustive()
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        // Waking the blocking accept() with a self-connection lets the accept
        // thread observe `running == false` and exit.
        let _ = UnixStream::connect(&self.socket_path);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        self.shared.shutdown_all_clients();
        let _ = fs::remove_file(&self.socket_path);
    }
}

fn accept_loop(
    listener: UnixListener,
    shared: Arc<ServerShared>,
    running: Arc<AtomicBool>,
    config: ServerConfig,
) {
    loop {
        match listener.accept() {
            Ok((stream, _address)) => {
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                let shared = Arc::clone(&shared);
                let config = config.clone();
                let spawn_result = thread::Builder::new()
                    .name("foxycat-ipc-client".to_owned())
                    .spawn(move || handle_connection(stream, shared, config));
                if let Err(error) = spawn_result {
                    eprintln!("foxycat-ipc: failed to spawn client thread: {error}");
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => {
                if running.load(Ordering::SeqCst) {
                    eprintln!("foxycat-ipc: accept failed: {error}");
                }
                break;
            }
        }
    }
}

/// Cloneable handle for mutating canonical server state and broadcasting IPC
/// events (used by the WM or tests).
#[derive(Clone)]
pub struct ServerHandle {
    shared: Arc<ServerShared>,
}

impl ServerHandle {
    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().state.snapshot()
    }

    /// Number of currently attached (handshaken) clients.
    pub fn client_count(&self) -> usize {
        self.shared.lock().clients.len()
    }

    pub fn upsert_workspace(&self, workspace: WorkspaceInfo) {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        inner.state.upsert_workspace(workspace.clone());
        broadcast_messages(
            &config,
            &mut inner,
            [ServerMessage::WorkspaceUpdated { workspace }],
        );
    }

    pub fn remove_workspace(&self, id: u64) -> bool {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        if !inner.state.remove_workspace(id) {
            return false;
        }
        broadcast_messages(
            &config,
            &mut inner,
            [ServerMessage::WorkspaceRemoved { id }],
        );
        true
    }

    pub fn upsert_output(&self, output: OutputInfo) {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        inner.state.upsert_output(output.clone());
        broadcast_messages(
            &config,
            &mut inner,
            [ServerMessage::OutputUpdated { output }],
        );
    }

    pub fn remove_output(&self, id: u64) -> bool {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        if !inner.state.remove_output(id) {
            return false;
        }
        broadcast_messages(&config, &mut inner, [ServerMessage::OutputRemoved { id }]);
        true
    }

    pub fn upsert_toplevel(&self, toplevel: ToplevelInfo) {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        inner.state.upsert_toplevel(toplevel.clone());
        broadcast_messages(
            &config,
            &mut inner,
            [ServerMessage::ToplevelUpdated { toplevel }],
        );
    }

    /// Removes a toplevel, clearing focus if it was focused. Returns false when
    /// the ID was unknown.
    pub fn remove_toplevel(&self, id: u64) -> bool {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        let Some(events) = inner.state.remove_toplevel(id) else {
            return false;
        };
        broadcast_messages(&config, &mut inner, events);
        true
    }

    /// Sets or clears keyboard focus. Returns false when `toplevel_id` is not a
    /// known toplevel (focus is unchanged in that case). Emits `focus_changed`
    /// only when the value actually changes.
    pub fn set_focus(&self, toplevel_id: Option<u64>) -> bool {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        match inner.state.set_focus(toplevel_id) {
            Err(()) => false,
            Ok(Some(event)) => {
                broadcast_messages(&config, &mut inner, [event]);
                true
            }
            Ok(None) => true,
        }
    }

    /// Broadcasts an additive `window_switcher_updated` event to attached IPC
    /// clients without mutating snapshot state (FR-COMMON-026).
    pub fn broadcast_window_switcher(
        &self,
        active: bool,
        selected_toplevel: Option<u64>,
        toplevels: Vec<ToplevelInfo>,
    ) {
        let config = self.shared.config.clone();
        let mut inner = self.shared.lock();
        broadcast_messages(
            &config,
            &mut inner,
            [ServerMessage::WindowSwitcherUpdated {
                active,
                selected_toplevel,
                toplevels,
            }],
        );
    }
}

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

struct ServerShared {
    inner: Mutex<SharedState>,
    next_client_id: AtomicU64,
    config: ServerConfig,
    handler: Option<Arc<dyn RequestHandler>>,
}

impl ServerShared {
    fn new(config: ServerConfig, handler: Option<Arc<dyn RequestHandler>>) -> Self {
        Self {
            inner: Mutex::new(SharedState {
                state: IpcState::default(),
                clients: HashMap::new(),
            }),
            next_client_id: AtomicU64::new(1),
            config,
            handler,
        }
    }

    fn lock(&self) -> MutexGuard<'_, SharedState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn on_frame_written(&self, client_id: u64, frame_len: usize) {
        let mut inner = self.lock();
        if let Some(entry) = inner.clients.get_mut(&client_id) {
            entry.queued_bytes = entry.queued_bytes.saturating_sub(frame_len);
        }
    }

    fn remove_client(&self, client_id: u64, shutdown: bool) {
        let mut inner = self.lock();
        if let Some(entry) = inner.clients.remove(&client_id)
            && shutdown
        {
            let _ = entry.control.shutdown(std::net::Shutdown::Both);
        }
    }

    fn shutdown_all_clients(&self) {
        let mut inner = self.lock();
        for (_, entry) in inner.clients.drain() {
            let _ = entry.control.shutdown(std::net::Shutdown::Both);
        }
    }

    fn send_error(&self, client_id: u64, code: &str, message: impl Into<String>) {
        let frame = match encode_frame(&ServerMessage::error(code, message)) {
            Ok(frame) => Arc::new(frame),
            Err(error) => {
                eprintln!("foxycat-ipc: failed to encode error message: {error}");
                return;
            }
        };
        let config = self.config.clone();
        let mut inner = self.lock();
        send_to_client_locked(&config, &mut inner, client_id, frame);
    }

    fn handle_request(&self, client_id: u64, request_id: u64, command: Command) {
        let config = self.config.clone();
        if matches!(command, Command::Unknown(_)) {
            let response = ServerMessage::Response(Response::error(
                request_id,
                error_codes::UNKNOWN_COMMAND,
                "unknown command",
            ));
            let mut inner = self.lock();
            send_message_to_client_locked(&config, &mut inner, client_id, &response);
            return;
        }
        if let Some(handler) = &self.handler {
            let response = handler.handle_request(request_id, command);
            let mut inner = self.lock();
            send_message_to_client_locked(
                &config,
                &mut inner,
                client_id,
                &ServerMessage::Response(response),
            );
            return;
        }

        let mut inner = self.lock();
        let result = match command {
            Command::Unknown(_) => Err(CommandFailure {
                code: error_codes::UNKNOWN_COMMAND,
                message: "unknown command".to_owned(),
            }),
            Command::ActivateWorkspace { workspace_id } => {
                inner.state.activate_workspace(workspace_id)
            }
            Command::FocusToplevel { toplevel_id } => inner.state.focus_toplevel(toplevel_id),
            Command::CloseToplevel { toplevel_id } => inner.state.close_toplevel(toplevel_id),
        };

        match result {
            Ok(events) => {
                broadcast_messages(&config, &mut inner, events);
                let response = ServerMessage::Response(Response::ok(request_id));
                send_message_to_client_locked(&config, &mut inner, client_id, &response);
            }
            Err(failure) => {
                let response = ServerMessage::Response(Response::error(
                    request_id,
                    failure.code,
                    failure.message,
                ));
                send_message_to_client_locked(&config, &mut inner, client_id, &response);
            }
        }
    }
}

#[derive(Default)]
struct SharedState {
    state: IpcState,
    clients: HashMap<u64, ClientEntry>,
}

struct ClientEntry {
    tx: mpsc::Sender<Arc<Vec<u8>>>,
    control: UnixStream,
    queued_bytes: usize,
}

#[derive(Default)]
struct IpcState {
    workspaces: Vec<WorkspaceInfo>,
    outputs: Vec<OutputInfo>,
    toplevels: Vec<ToplevelInfo>,
    focused_toplevel: Option<u64>,
}

struct CommandFailure {
    code: &'static str,
    message: String,
}

impl IpcState {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            workspaces: self.workspaces.clone(),
            outputs: self.outputs.clone(),
            toplevels: self.toplevels.clone(),
            focused_toplevel: self.focused_toplevel,
        }
    }

    fn upsert_workspace(&mut self, workspace: WorkspaceInfo) {
        if let Some(existing) = self
            .workspaces
            .iter_mut()
            .find(|existing| existing.id == workspace.id)
        {
            *existing = workspace;
        } else {
            self.workspaces.push(workspace);
        }
    }

    fn remove_workspace(&mut self, id: u64) -> bool {
        let before = self.workspaces.len();
        self.workspaces.retain(|workspace| workspace.id != id);
        self.workspaces.len() != before
    }

    fn upsert_output(&mut self, output: OutputInfo) {
        if let Some(existing) = self
            .outputs
            .iter_mut()
            .find(|existing| existing.id == output.id)
        {
            *existing = output;
        } else {
            self.outputs.push(output);
        }
    }

    fn remove_output(&mut self, id: u64) -> bool {
        let before = self.outputs.len();
        self.outputs.retain(|output| output.id != id);
        self.outputs.len() != before
    }

    fn upsert_toplevel(&mut self, toplevel: ToplevelInfo) {
        if let Some(existing) = self
            .toplevels
            .iter_mut()
            .find(|existing| existing.id == toplevel.id)
        {
            *existing = toplevel;
        } else {
            self.toplevels.push(toplevel);
        }
    }

    fn remove_toplevel(&mut self, id: u64) -> Option<Vec<ServerMessage>> {
        let before = self.toplevels.len();
        self.toplevels.retain(|toplevel| toplevel.id != id);
        if self.toplevels.len() == before {
            return None;
        }
        let mut events = vec![ServerMessage::ToplevelRemoved { id }];
        if self.focused_toplevel == Some(id) {
            self.focused_toplevel = None;
            events.push(ServerMessage::FocusChanged { toplevel_id: None });
        }
        Some(events)
    }

    fn set_focus(&mut self, toplevel_id: Option<u64>) -> Result<Option<ServerMessage>, ()> {
        if let Some(id) = toplevel_id
            && !self.toplevels.iter().any(|toplevel| toplevel.id == id)
        {
            return Err(());
        }
        if self.focused_toplevel == toplevel_id {
            return Ok(None);
        }
        self.focused_toplevel = toplevel_id;
        Ok(Some(ServerMessage::FocusChanged { toplevel_id }))
    }

    fn activate_workspace(
        &mut self,
        workspace_id: u64,
    ) -> Result<Vec<ServerMessage>, CommandFailure> {
        if !self
            .workspaces
            .iter()
            .any(|workspace| workspace.id == workspace_id)
        {
            return Err(invalid_id(format!("unknown workspace id {workspace_id}")));
        }
        let mut events = Vec::new();
        for workspace in &mut self.workspaces {
            let should_be_active = workspace.id == workspace_id;
            if workspace.active != should_be_active {
                workspace.active = should_be_active;
                events.push(ServerMessage::WorkspaceUpdated {
                    workspace: workspace.clone(),
                });
            }
        }
        Ok(events)
    }

    fn focus_toplevel(&mut self, toplevel_id: u64) -> Result<Vec<ServerMessage>, CommandFailure> {
        let Some(toplevel) = self
            .toplevels
            .iter()
            .find(|toplevel| toplevel.id == toplevel_id)
            .cloned()
        else {
            return Err(invalid_id(format!("unknown toplevel id {toplevel_id}")));
        };
        let mut events = Vec::new();
        if let Some(workspace_id) = toplevel.workspace_id
            && self
                .workspaces
                .iter()
                .any(|workspace| workspace.id == workspace_id)
        {
            events.extend(self.activate_workspace(workspace_id)?);
        }
        if self.focused_toplevel != Some(toplevel_id) {
            self.focused_toplevel = Some(toplevel_id);
            events.push(ServerMessage::FocusChanged {
                toplevel_id: Some(toplevel_id),
            });
        }
        Ok(events)
    }

    fn close_toplevel(&mut self, toplevel_id: u64) -> Result<Vec<ServerMessage>, CommandFailure> {
        match self.remove_toplevel(toplevel_id) {
            Some(events) => Ok(events),
            None => Err(invalid_id(format!("unknown toplevel id {toplevel_id}"))),
        }
    }
}

fn invalid_id(message: String) -> CommandFailure {
    CommandFailure {
        code: error_codes::INVALID_ID,
        message,
    }
}

// ---------------------------------------------------------------------------
// Outgoing queues and connection handling
// ---------------------------------------------------------------------------

fn broadcast_messages(
    config: &ServerConfig,
    state: &mut SharedState,
    messages: impl IntoIterator<Item = ServerMessage>,
) {
    for message in messages {
        match encode_frame(&message) {
            Ok(frame) => broadcast_frame_locked(config, state, Arc::new(frame)),
            Err(error) => eprintln!("foxycat-ipc: failed to encode event: {error}"),
        }
    }
}

fn broadcast_frame_locked(config: &ServerConfig, state: &mut SharedState, frame: Arc<Vec<u8>>) {
    let mut remove_ids = Vec::new();
    for (client_id, entry) in state.clients.iter_mut() {
        let over_limit = entry.queued_bytes.saturating_add(frame.len()) > config.max_outgoing_bytes;
        if over_limit || entry.tx.send(Arc::clone(&frame)).is_err() {
            remove_ids.push(*client_id);
        } else {
            entry.queued_bytes += frame.len();
        }
    }
    for client_id in remove_ids {
        if let Some(entry) = state.clients.remove(&client_id) {
            eprintln!(
                "foxycat-ipc: disconnecting client {client_id}: outgoing buffer limit exceeded or writer closed"
            );
            let _ = entry.control.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn send_to_client_locked(
    config: &ServerConfig,
    state: &mut SharedState,
    client_id: u64,
    frame: Arc<Vec<u8>>,
) -> bool {
    let over_limit = match state.clients.get(&client_id) {
        Some(entry) => entry.queued_bytes.saturating_add(frame.len()) > config.max_outgoing_bytes,
        None => return false,
    };
    if !over_limit
        && let Some(entry) = state.clients.get_mut(&client_id)
        && entry.tx.send(Arc::clone(&frame)).is_ok()
    {
        entry.queued_bytes += frame.len();
        return true;
    }
    if let Some(entry) = state.clients.remove(&client_id) {
        eprintln!(
            "foxycat-ipc: disconnecting client {client_id}: outgoing buffer limit exceeded or writer closed"
        );
        let _ = entry.control.shutdown(std::net::Shutdown::Both);
    }
    false
}

fn send_message_to_client_locked(
    config: &ServerConfig,
    state: &mut SharedState,
    client_id: u64,
    message: &ServerMessage,
) -> bool {
    match encode_frame(message) {
        Ok(frame) => send_to_client_locked(config, state, client_id, Arc::new(frame)),
        Err(error) => {
            eprintln!("foxycat-ipc: failed to encode message: {error}");
            false
        }
    }
}

fn write_error_and_shutdown(stream: &mut UnixStream, code: &str, message: impl Into<String>) {
    let message = ServerMessage::error(code, message);
    if let Ok(frame) = encode_frame(&message) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
        let _ = stream.write_all(&frame);
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

fn handle_connection(mut stream: UnixStream, shared: Arc<ServerShared>, config: ServerConfig) {
    let _ = stream.set_read_timeout(Some(config.handshake_timeout));
    let first_payload = match read_frame(&mut stream) {
        Ok(payload) => payload,
        Err(FrameReadError::Eof) => return,
        Err(FrameReadError::TooLarge(_)) => {
            write_error_and_shutdown(
                &mut stream,
                error_codes::FRAME_TOO_LARGE,
                "frame exceeds maximum size",
            );
            return;
        }
        Err(FrameReadError::Io(error))
            if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            write_error_and_shutdown(
                &mut stream,
                error_codes::HANDSHAKE_TIMEOUT,
                format!(
                    "handshake not completed within {:?}",
                    config.handshake_timeout
                ),
            );
            return;
        }
        Err(FrameReadError::Io(_)) => return,
    };

    let protocol_version = match serde_json::from_slice::<ClientMessage>(&first_payload) {
        Ok(ClientMessage::Hello {
            protocol_version, ..
        }) => protocol_version,
        Ok(_) => {
            write_error_and_shutdown(
                &mut stream,
                error_codes::HANDSHAKE_REQUIRED,
                "first message must be hello",
            );
            return;
        }
        Err(error) => {
            write_error_and_shutdown(
                &mut stream,
                error_codes::INVALID_MESSAGE,
                format!("malformed hello message: {error}"),
            );
            return;
        }
    };
    if protocol_version != crate::protocol::PROTOCOL_VERSION {
        write_error_and_shutdown(
            &mut stream,
            error_codes::VERSION_MISMATCH,
            format!(
                "unsupported protocol version {protocol_version}; expected {}",
                crate::protocol::PROTOCOL_VERSION
            ),
        );
        return;
    }
    if stream.set_read_timeout(None).is_err() {
        return;
    }

    let writer_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("foxycat-ipc: failed to clone stream for writer: {error}");
            return;
        }
    };
    let control_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("foxycat-ipc: failed to clone stream for control: {error}");
            return;
        }
    };

    let client_id = shared.next_client_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel::<Arc<Vec<u8>>>();
    let writer_shared = Arc::clone(&shared);
    let writer_result = thread::Builder::new()
        .name(format!("foxycat-ipc-writer-{client_id}"))
        .spawn(move || writer_loop(rx, writer_stream, writer_shared, client_id));
    if let Err(error) = writer_result {
        eprintln!("foxycat-ipc: failed to spawn writer thread: {error}");
        return;
    }

    {
        let mut inner = shared.lock();
        let welcome = encode_frame(&ServerMessage::Welcome {
            protocol_version: crate::protocol::PROTOCOL_VERSION,
            server_version: SERVER_VERSION.to_owned(),
        });
        let snapshot = encode_frame(&ServerMessage::Snapshot(inner.state.snapshot()));
        inner.clients.insert(
            client_id,
            ClientEntry {
                tx,
                control: control_stream,
                queued_bytes: 0,
            },
        );
        if let Ok(frame) = welcome {
            send_to_client_locked(&config, &mut inner, client_id, Arc::new(frame));
        }
        if let Ok(frame) = snapshot {
            send_to_client_locked(&config, &mut inner, client_id, Arc::new(frame));
        }
    }

    loop {
        let payload = match read_frame(&mut stream) {
            Ok(payload) => payload,
            Err(FrameReadError::Eof) => {
                shared.remove_client(client_id, true);
                return;
            }
            Err(FrameReadError::TooLarge(_)) => {
                shared.send_error(
                    client_id,
                    error_codes::FRAME_TOO_LARGE,
                    "frame exceeds maximum size",
                );
                shared.remove_client(client_id, false);
                return;
            }
            Err(FrameReadError::Io(_)) => {
                shared.remove_client(client_id, true);
                return;
            }
        };

        match serde_json::from_slice::<ClientMessage>(&payload) {
            Ok(ClientMessage::Request {
                request_id,
                command,
            }) => shared.handle_request(client_id, request_id, command),
            Ok(ClientMessage::Unknown(_)) => {
                shared.send_error(
                    client_id,
                    error_codes::INVALID_MESSAGE,
                    "unknown client message type",
                );
            }
            Ok(ClientMessage::Hello { .. }) => {
                shared.send_error(
                    client_id,
                    error_codes::INVALID_MESSAGE,
                    "unexpected duplicate hello",
                );
            }
            Err(error) => {
                shared.send_error(
                    client_id,
                    error_codes::INVALID_MESSAGE,
                    format!("malformed message: {error}"),
                );
                shared.remove_client(client_id, false);
                return;
            }
        }
    }
}

fn writer_loop(
    rx: mpsc::Receiver<Arc<Vec<u8>>>,
    mut stream: UnixStream,
    shared: Arc<ServerShared>,
    client_id: u64,
) {
    while let Ok(frame) = rx.recv() {
        if stream.write_all(&frame).is_err() {
            break;
        }
        shared.on_frame_written(client_id, frame.len());
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
    shared.remove_client(client_id, true);
}
