use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

use foxycat_ipc::{
    ClientMessage, Command, FrameReadError, IpcServer, MAX_FRAME_SIZE, OutputInfo,
    PROTOCOL_VERSION, Response, ServerConfig, ServerHandle, ServerMessage, Snapshot, ToplevelInfo,
    WorkspaceInfo, error_codes, read_frame, read_message, write_frame, write_message,
};

const READ_TIMEOUT: Duration = Duration::from_secs(4);

fn connect(server: &IpcServer) -> UnixStream {
    let stream = UnixStream::connect(server.socket_path()).expect("connect to IPC socket");
    stream.set_read_timeout(Some(READ_TIMEOUT)).unwrap();
    stream.set_write_timeout(Some(READ_TIMEOUT)).unwrap();
    stream
}

fn send_hello(stream: &mut UnixStream) {
    write_message(
        stream,
        &ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "foxycat-shell".into(),
            client_version: "0.1.0".into(),
        },
    )
    .unwrap();
}

fn read_msg(stream: &mut UnixStream) -> ServerMessage {
    read_message::<_, ServerMessage>(stream)
        .expect("read server message")
        .expect("unexpected EOF")
}

fn attach(server: &IpcServer) -> (UnixStream, Snapshot) {
    let mut stream = connect(server);
    send_hello(&mut stream);
    match read_msg(&mut stream) {
        ServerMessage::Welcome {
            protocol_version, ..
        } => assert_eq!(protocol_version, PROTOCOL_VERSION),
        other => panic!("expected welcome, got {other:?}"),
    }
    match read_msg(&mut stream) {
        ServerMessage::Snapshot(snapshot) => (stream, snapshot),
        other => panic!("expected snapshot, got {other:?}"),
    }
}

fn send_request(stream: &mut UnixStream, request_id: u64, command: Command) {
    write_message(
        stream,
        &ClientMessage::Request {
            request_id,
            command,
        },
    )
    .unwrap();
}

fn expect_response(stream: &mut UnixStream) -> Response {
    match read_msg(stream) {
        ServerMessage::Response(response) => response,
        other => panic!("expected response, got {other:?}"),
    }
}

fn expect_closed(stream: &mut UnixStream) {
    match read_frame(stream) {
        Err(FrameReadError::Eof) => {}
        Err(FrameReadError::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::BrokenPipe
            ) => {}
        other => panic!("expected closed connection, got {other:?}"),
    }
}

fn expect_no_message(stream: &mut UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_millis(80)))
        .unwrap();
    let result = read_frame(stream);
    stream.set_read_timeout(Some(READ_TIMEOUT)).unwrap();
    match result {
        Err(FrameReadError::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) => {}
        other => panic!("expected no message, got {other:?}"),
    }
}

fn workspace(id: u64, name: &str, active: bool) -> WorkspaceInfo {
    WorkspaceInfo {
        id,
        name: name.into(),
        active,
    }
}

fn output(id: u64, name: &str, primary: bool) -> OutputInfo {
    OutputInfo {
        id,
        name: name.into(),
        primary,
        logical_width: 1920,
        logical_height: 1080,
        scale: 1.0,
    }
}

fn toplevel(id: u64, app_id: &str, title: &str, workspace_id: Option<u64>) -> ToplevelInfo {
    ToplevelInfo {
        id,
        app_id: app_id.into(),
        title: title.into(),
        workspace_id,
    }
}

fn apply_event(state: &mut Snapshot, message: ServerMessage) {
    match message {
        ServerMessage::WorkspaceUpdated { workspace } => {
            if let Some(existing) = state
                .workspaces
                .iter_mut()
                .find(|item| item.id == workspace.id)
            {
                *existing = workspace;
            } else {
                state.workspaces.push(workspace);
            }
        }
        ServerMessage::WorkspaceRemoved { id } => {
            state.workspaces.retain(|item| item.id != id);
        }
        ServerMessage::OutputUpdated { output } => {
            if let Some(existing) = state.outputs.iter_mut().find(|item| item.id == output.id) {
                *existing = output;
            } else {
                state.outputs.push(output);
            }
        }
        ServerMessage::OutputRemoved { id } => {
            state.outputs.retain(|item| item.id != id);
        }
        ServerMessage::ToplevelUpdated { toplevel } => {
            if let Some(existing) = state
                .toplevels
                .iter_mut()
                .find(|item| item.id == toplevel.id)
            {
                *existing = toplevel;
            } else {
                state.toplevels.push(toplevel);
            }
        }
        ServerMessage::ToplevelRemoved { id } => {
            state.toplevels.retain(|item| item.id != id);
        }
        ServerMessage::FocusChanged { toplevel_id } => {
            state.focused_toplevel = toplevel_id;
        }
        other => panic!("unexpected event {other:?}"),
    }
}

fn seed_basic(handle: &ServerHandle) {
    handle.upsert_workspace(workspace(1, "1", true));
    handle.upsert_workspace(workspace(2, "2", false));
    handle.upsert_output(output(1, "DP-1", true));
    handle.upsert_toplevel(toplevel(10, "foxycat-terminal", "Terminal", Some(1)));
}

#[test]
fn binds_with_private_permissions_and_rejects_invalid_runtime_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let runtime_dir = dir.path().join("run");
    std::fs::create_dir(&runtime_dir).unwrap();

    let server = IpcServer::bind(&runtime_dir).expect("bind server");
    let socket = server.socket_path().to_path_buf();
    assert_eq!(socket, runtime_dir.join("foxycat").join("wm.sock"));
    assert!(socket.exists());

    let dir_mode = std::fs::metadata(socket.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700, "runtime subdirectory must be 0700");
    let socket_mode = std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777;
    assert_eq!(socket_mode, 0o600, "socket must be 0600");

    drop(server);
    assert!(!socket.exists(), "socket must be removed on drop");

    // Runtime directory that does not exist: error, no fallback location.
    let missing = dir.path().join("does-not-exist");
    match IpcServer::bind(&missing) {
        Err(foxycat_ipc::BindError::RuntimeDir(_)) => {}
        other => panic!("expected RuntimeDir error, got {other:?}"),
    }
    assert!(!missing.exists());

    // Runtime "directory" that is actually a regular file.
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, b"x").unwrap();
    match IpcServer::bind(&file) {
        Err(foxycat_ipc::BindError::RuntimeDir(_)) => {}
        other => panic!("expected RuntimeDir error, got {other:?}"),
    }
}

#[test]
fn second_server_fails_and_stale_socket_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    match IpcServer::bind(dir.path()) {
        Err(foxycat_ipc::BindError::AlreadyInUse(_)) => {}
        other => panic!("expected AlreadyInUse, got {other:?}"),
    }

    let old_path = server.socket_path().to_path_buf();
    drop(server);
    assert!(!old_path.exists());

    // A socket file with no listener is stale and gets replaced.
    let foxycat_dir = dir.path().join("foxycat");
    std::fs::create_dir_all(&foxycat_dir).unwrap();
    let stale_path = foxycat_dir.join("wm.sock");
    let listener = UnixListener::bind(&stale_path).unwrap();
    drop(listener);
    assert!(
        stale_path.exists(),
        "dropping listener leaves stale socket file"
    );

    let server = IpcServer::bind(dir.path()).expect("bind over stale socket");
    assert_eq!(server.socket_path(), stale_path.as_path());
    drop(server);

    // A regular file at the socket path must not be deleted.
    std::fs::write(&stale_path, b"not a socket").unwrap();
    match IpcServer::bind(dir.path()) {
        Err(foxycat_ipc::BindError::NotASocket(path)) => assert_eq!(path, stale_path),
        other => panic!("expected NotASocket, got {other:?}"),
    }
    assert_eq!(std::fs::read(&stale_path).unwrap(), b"not a socket");
}

#[test]
fn handshake_snapshot_and_raw_wire_format() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);
    handle.upsert_toplevel(toplevel(11, "foxycat-files", "Home", Some(2)));
    handle.set_focus(Some(10));

    let mut stream = connect(&server);
    // Raw hello with an unknown extra field (must be ignored) to verify wire format.
    let raw_hello = br#"{"type":"hello","protocol_version":1,"client":"foxycat-shell","client_version":"0.1.0","future_field":true}"#;
    write_frame(&mut stream, raw_hello).unwrap();

    let welcome_payload = read_frame(&mut stream).unwrap();
    let welcome: serde_json::Value = serde_json::from_slice(&welcome_payload).unwrap();
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(welcome["protocol_version"], 1);
    assert!(welcome["server_version"].is_string());

    let snapshot_payload = read_frame(&mut stream).unwrap();
    let raw_snapshot: serde_json::Value = serde_json::from_slice(&snapshot_payload).unwrap();
    assert_eq!(raw_snapshot["type"], "snapshot");
    assert_eq!(raw_snapshot["focused_toplevel"], 10);
    assert_eq!(raw_snapshot["workspaces"][0]["name"], "1");
    assert_eq!(raw_snapshot["outputs"][0]["logical_width"], 1920);
    assert_eq!(raw_snapshot["outputs"][0]["scale"], 1.0);
    assert_eq!(raw_snapshot["toplevels"][1]["app_id"], "foxycat-files");

    // Decoding into the typed enum must match the server's snapshot.
    let decoded: ServerMessage = serde_json::from_slice(&snapshot_payload).unwrap();
    let ServerMessage::Snapshot(snapshot) = decoded else {
        panic!("expected snapshot");
    };
    assert_eq!(snapshot, handle.snapshot());
    assert_eq!(snapshot.workspaces.len(), 2);
    assert_eq!(snapshot.toplevels.len(), 2);
    assert_eq!(snapshot.focused_toplevel, Some(10));
}

#[test]
fn broadcast_events_keep_all_clients_consistent_with_server_state() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);

    let (mut client_a, mut state_a) = attach(&server);
    let (mut client_b, mut state_b) = attach(&server);
    assert_eq!(state_a, handle.snapshot());
    assert_eq!(state_b, handle.snapshot());
    assert_eq!(handle.client_count(), 2);

    let events = vec![
        {
            handle.upsert_workspace(workspace(2, "Work", false));
            ServerMessage::WorkspaceUpdated {
                workspace: workspace(2, "Work", false),
            }
        },
        {
            let updated_output = OutputInfo {
                logical_width: 2560,
                logical_height: 1440,
                scale: 1.5,
                ..output(1, "DP-1", true)
            };
            handle.upsert_output(updated_output.clone());
            ServerMessage::OutputUpdated {
                output: updated_output,
            }
        },
        {
            let new_toplevel = toplevel(11, "foxycat-files", "Home", Some(2));
            handle.upsert_toplevel(new_toplevel.clone());
            ServerMessage::ToplevelUpdated {
                toplevel: new_toplevel,
            }
        },
        {
            handle.set_focus(Some(10));
            ServerMessage::FocusChanged {
                toplevel_id: Some(10),
            }
        },
        {
            handle.upsert_toplevel(toplevel(10, "foxycat-terminal", "vim", Some(1)));
            ServerMessage::ToplevelUpdated {
                toplevel: toplevel(10, "foxycat-terminal", "vim", Some(1)),
            }
        },
        {
            assert!(handle.remove_toplevel(10));
            ServerMessage::ToplevelRemoved { id: 10 }
        },
        {
            // Removing the focused toplevel also clears focus.
            ServerMessage::FocusChanged { toplevel_id: None }
        },
        {
            assert!(handle.remove_workspace(2));
            ServerMessage::WorkspaceRemoved { id: 2 }
        },
        {
            assert!(handle.remove_output(1));
            ServerMessage::OutputRemoved { id: 1 }
        },
    ];

    for expected in events {
        let message_a = read_msg(&mut client_a);
        let message_b = read_msg(&mut client_b);
        assert_eq!(message_a, expected);
        assert_eq!(message_b, expected);
        apply_event(&mut state_a, message_a);
        apply_event(&mut state_b, message_b);
    }

    assert_eq!(state_a, handle.snapshot());
    assert_eq!(state_b, handle.snapshot());

    // Invalid/unknown handle operations do not emit events.
    assert!(!handle.remove_workspace(99));
    assert!(!handle.remove_output(99));
    assert!(!handle.remove_toplevel(99));
    assert!(!handle.set_focus(Some(99)));
    expect_no_message(&mut client_a);
    expect_no_message(&mut client_b);
}

#[test]
fn window_switcher_broadcast_reaches_clients_without_mutating_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);
    let (mut client, state) = attach(&server);

    let candidates = vec![toplevel(10, "foxycat-terminal", "Terminal", Some(1))];
    handle.broadcast_window_switcher(true, Some(10), candidates.clone());
    let active = read_msg(&mut client);
    assert_eq!(
        active,
        ServerMessage::WindowSwitcherUpdated {
            active: true,
            selected_toplevel: Some(10),
            toplevels: candidates,
        }
    );
    assert_eq!(
        handle.snapshot(),
        state,
        "switcher event must not mutate state"
    );

    handle.broadcast_window_switcher(false, None, Vec::new());
    assert_eq!(
        read_msg(&mut client),
        ServerMessage::WindowSwitcherUpdated {
            active: false,
            selected_toplevel: None,
            toplevels: Vec::new(),
        }
    );
    assert_eq!(handle.snapshot(), state);
}

#[test]
fn request_commands_broadcast_events_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);
    handle.upsert_toplevel(toplevel(11, "foxycat-files", "Home", Some(2)));

    let (mut client_a, _) = attach(&server);
    let (mut client_b, _) = attach(&server);

    // 1. activate_workspace 2: ws1 deactivated, ws2 activated, then response to requester.
    send_request(
        &mut client_a,
        1,
        Command::ActivateWorkspace { workspace_id: 2 },
    );
    let ev1 = ServerMessage::WorkspaceUpdated {
        workspace: workspace(1, "1", false),
    };
    let ev2 = ServerMessage::WorkspaceUpdated {
        workspace: workspace(2, "2", true),
    };
    for stream in [&mut client_a, &mut client_b] {
        assert_eq!(read_msg(stream), ev1);
        assert_eq!(read_msg(stream), ev2);
    }
    let response = expect_response(&mut client_a);
    assert_eq!(response, Response::ok(1));
    expect_no_message(&mut client_b);

    // 2. focus_toplevel 11: workspace already active -> only focus_changed.
    send_request(&mut client_a, 2, Command::FocusToplevel { toplevel_id: 11 });
    let focus = ServerMessage::FocusChanged {
        toplevel_id: Some(11),
    };
    assert_eq!(read_msg(&mut client_a), focus);
    assert_eq!(read_msg(&mut client_b), focus);
    assert_eq!(expect_response(&mut client_a), Response::ok(2));

    // 3. Focusing the already-focused toplevel: ok, no events.
    send_request(&mut client_a, 3, Command::FocusToplevel { toplevel_id: 11 });
    assert_eq!(expect_response(&mut client_a), Response::ok(3));
    expect_no_message(&mut client_b);

    // 4. Invalid IDs return error responses and keep the connection alive.
    send_request(
        &mut client_a,
        4,
        Command::ActivateWorkspace { workspace_id: 999 },
    );
    let response = expect_response(&mut client_a);
    assert!(!response.ok);
    assert_eq!(
        response.error.as_ref().unwrap().code,
        error_codes::INVALID_ID
    );
    expect_no_message(&mut client_b);

    // Connection still works; focusing toplevel 10 switches workspace back to 1.
    send_request(&mut client_a, 5, Command::FocusToplevel { toplevel_id: 10 });
    let events = [
        ServerMessage::WorkspaceUpdated {
            workspace: workspace(1, "1", true),
        },
        ServerMessage::WorkspaceUpdated {
            workspace: workspace(2, "2", false),
        },
        ServerMessage::FocusChanged {
            toplevel_id: Some(10),
        },
    ];
    for stream in [&mut client_a, &mut client_b] {
        for event in &events {
            assert_eq!(&read_msg(stream), event);
        }
    }
    assert_eq!(expect_response(&mut client_a), Response::ok(5));

    // 5. Unknown command type: error response, connection stays open.
    write_frame(
        &mut client_a,
        br#"{"type":"request","request_id":6,"command":{"type":"warp_drive","factor":9}}"#,
    )
    .unwrap();
    let response = expect_response(&mut client_a);
    assert!(!response.ok);
    assert_eq!(
        response.error.as_ref().unwrap().code,
        error_codes::UNKNOWN_COMMAND
    );
    expect_no_message(&mut client_b);

    // 6. close_toplevel: removed + focus cleared, response ok.
    send_request(&mut client_a, 7, Command::CloseToplevel { toplevel_id: 10 });
    let close_events = [
        ServerMessage::ToplevelRemoved { id: 10 },
        ServerMessage::FocusChanged { toplevel_id: None },
    ];
    for stream in [&mut client_a, &mut client_b] {
        for event in &close_events {
            assert_eq!(&read_msg(stream), event);
        }
    }
    assert_eq!(expect_response(&mut client_a), Response::ok(7));

    // 7. Closing the same toplevel again -> invalid_id error, connection still alive.
    send_request(&mut client_a, 8, Command::CloseToplevel { toplevel_id: 10 });
    let response = expect_response(&mut client_a);
    assert!(!response.ok);
    assert_eq!(
        response.error.as_ref().unwrap().code,
        error_codes::INVALID_ID
    );
    expect_no_message(&mut client_b);

    // 8. Server state matches expectations.
    let snapshot = handle.snapshot();
    assert_eq!(snapshot.toplevels.len(), 1);
    assert_eq!(snapshot.toplevels[0].id, 11);
    assert_eq!(snapshot.focused_toplevel, None);
}

#[test]
fn handshake_violations_return_error_and_close_without_hurting_server() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);

    // (a) Request before hello.
    {
        let mut stream = connect(&server);
        send_request(
            &mut stream,
            1,
            Command::ActivateWorkspace { workspace_id: 1 },
        );
        match read_msg(&mut stream) {
            ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::HANDSHAKE_REQUIRED),
            other => panic!("expected handshake_required error, got {other:?}"),
        }
        expect_closed(&mut stream);
    }

    // (b) Version mismatch.
    {
        let mut stream = connect(&server);
        write_message(
            &mut stream,
            &ClientMessage::Hello {
                protocol_version: PROTOCOL_VERSION + 1,
                client: "future".into(),
                client_version: "9.0".into(),
            },
        )
        .unwrap();
        match read_msg(&mut stream) {
            ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::VERSION_MISMATCH),
            other => panic!("expected version_mismatch error, got {other:?}"),
        }
        expect_closed(&mut stream);
    }

    // (c) Malformed JSON as first frame.
    {
        let mut stream = connect(&server);
        write_frame(&mut stream, b"{not json").unwrap();
        match read_msg(&mut stream) {
            ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::INVALID_MESSAGE),
            other => panic!("expected invalid_message error, got {other:?}"),
        }
        expect_closed(&mut stream);
    }

    // (d) Unknown message type as first frame.
    {
        let mut stream = connect(&server);
        write_frame(&mut stream, br#"{"type":"dance"}"#).unwrap();
        match read_msg(&mut stream) {
            ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::HANDSHAKE_REQUIRED),
            other => panic!("expected handshake_required error, got {other:?}"),
        }
        expect_closed(&mut stream);
    }

    // (e) Oversized frame header as first frame (no body sent).
    {
        let mut stream = connect(&server);
        stream
            .write_all(&((MAX_FRAME_SIZE as u32) + 1).to_be_bytes())
            .unwrap();
        stream.flush().unwrap();
        match read_msg(&mut stream) {
            ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::FRAME_TOO_LARGE),
            other => panic!("expected frame_too_large error, got {other:?}"),
        }
        expect_closed(&mut stream);
    }

    // Server is still healthy and accepts a valid client.
    assert_eq!(handle.client_count(), 0);
    let (mut good, snapshot) = attach(&server);
    assert_eq!(snapshot, handle.snapshot());
    assert_eq!(handle.client_count(), 1);
    send_request(&mut good, 1, Command::ActivateWorkspace { workspace_id: 2 });
    let _ = read_msg(&mut good);
    let _ = read_msg(&mut good);
    assert_eq!(expect_response(&mut good), Response::ok(1));
}

#[test]
fn malformed_or_oversized_post_handshake_frames_only_close_that_client() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();
    seed_basic(&handle);

    let (mut good, _) = attach(&server);
    let (mut bad_json, _) = attach(&server);
    let (mut bad_large, _) = attach(&server);
    assert_eq!(handle.client_count(), 3);

    // Malformed JSON from bad_json.
    write_frame(&mut bad_json, b"{broken").unwrap();
    match read_msg(&mut bad_json) {
        ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::INVALID_MESSAGE),
        other => panic!("expected invalid_message error, got {other:?}"),
    }
    expect_closed(&mut bad_json);

    // Oversized frame from bad_large (header only).
    bad_large
        .write_all(&((MAX_FRAME_SIZE as u32) + 5).to_be_bytes())
        .unwrap();
    bad_large.flush().unwrap();
    match read_msg(&mut bad_large) {
        ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::FRAME_TOO_LARGE),
        other => panic!("expected frame_too_large error, got {other:?}"),
    }
    expect_closed(&mut bad_large);

    // Unknown client message type gets an error but keeps the connection alive.
    write_frame(&mut good, br#"{"type":"dance"}"#).unwrap();
    match read_msg(&mut good) {
        ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::INVALID_MESSAGE),
        other => panic!("expected invalid_message error, got {other:?}"),
    }

    // Wait until the two bad clients are gone.
    let deadline = Instant::now() + Duration::from_secs(3);
    while handle.client_count() != 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(handle.client_count(), 1);

    // The good client still receives broadcasts.
    handle.upsert_workspace(workspace(3, "3", false));
    assert_eq!(
        read_msg(&mut good),
        ServerMessage::WorkspaceUpdated {
            workspace: workspace(3, "3", false),
        }
    );

    // New clients can still connect.
    let (mut new_client, _) = attach(&server);
    assert_eq!(handle.client_count(), 2);
    send_request(
        &mut new_client,
        1,
        Command::ActivateWorkspace { workspace_id: 1 },
    );
    expect_response(&mut new_client);
}

#[test]
fn handshake_timeout_sends_error_and_closes() {
    let dir = tempfile::tempdir().unwrap();
    let config = ServerConfig {
        handshake_timeout: Duration::from_millis(150),
        ..ServerConfig::default()
    };
    let server = IpcServer::bind_with_config(dir.path(), config).unwrap();
    let handle = server.handle();

    let started = Instant::now();
    let mut stream = connect(&server);
    match read_msg(&mut stream) {
        ServerMessage::Error { code, .. } => assert_eq!(code, error_codes::HANDSHAKE_TIMEOUT),
        other => panic!("expected handshake_timeout error, got {other:?}"),
    }
    assert!(started.elapsed() >= Duration::from_millis(80));
    expect_closed(&mut stream);
    assert_eq!(handle.client_count(), 0);
}

#[test]
fn slow_client_is_disconnected_without_affecting_others() {
    let dir = tempfile::tempdir().unwrap();
    let config = ServerConfig {
        handshake_timeout: Duration::from_secs(5),
        max_outgoing_bytes: 256 * 1024,
    };
    let server = IpcServer::bind_with_config(dir.path(), config).unwrap();
    let handle = server.handle();
    seed_basic(&handle);

    let (slow, _) = attach(&server);
    let (healthy, _) = attach(&server);

    const EVENTS: usize = 400;
    const TITLE_LEN: usize = 8192;

    // Healthy client drains its stream concurrently.
    let healthy_reader = std::thread::spawn(move || {
        let mut healthy = healthy;
        let mut received = 0usize;
        let mut last_title = String::new();
        for _ in 0..EVENTS {
            match read_msg(&mut healthy) {
                ServerMessage::ToplevelUpdated { toplevel } => {
                    received += 1;
                    last_title = toplevel.title;
                }
                other => panic!("healthy client got unexpected message: {other:?}"),
            }
        }
        (healthy, received, last_title)
    });

    // Broadcast many large frames; the slow client never reads, so its
    // outgoing queue exceeds the 256 KiB limit and it gets disconnected.
    for index in 0..EVENTS {
        let mut title = "x".repeat(TITLE_LEN);
        title.push_str(&index.to_string());
        handle.upsert_toplevel(ToplevelInfo {
            id: 2,
            app_id: "foxycat-files".into(),
            title,
            workspace_id: Some(1),
        });
        if index % 4 == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    let deadline = Instant::now() + Duration::from_secs(4);
    while handle.client_count() != 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        handle.client_count(),
        1,
        "slow client should be disconnected, healthy client should remain"
    );

    let (_healthy, received, last_title) = healthy_reader.join().unwrap();
    assert_eq!(received, EVENTS);
    assert!(last_title.starts_with("xxx"));
    assert!(last_title.ends_with(&(EVENTS - 1).to_string()));

    drop(slow); // avoid unused warning; socket was shut down by server
}

#[test]
fn typical_snapshot_stays_under_size_target() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    let handle = server.handle();

    for i in 0..10_u64 {
        handle.upsert_workspace(workspace(i + 1, &(i + 1).to_string(), i == 0));
    }
    for i in 0..4_u64 {
        handle.upsert_output(OutputInfo {
            id: i + 1,
            name: format!("DP-{}", i + 1),
            primary: i == 0,
            logical_width: 1920,
            logical_height: 1080,
            scale: 1.0,
        });
    }
    for i in 0..100_u64 {
        handle.upsert_toplevel(ToplevelInfo {
            id: 1000 + i,
            app_id: format!("app-{}", i % 7),
            title: format!("Window title {i}"),
            workspace_id: Some((i % 10) + 1),
        });
    }
    handle.set_focus(Some(1000));

    let (mut stream, snapshot) = attach(&server);
    assert_eq!(snapshot, handle.snapshot());
    let frame_len = foxycat_ipc::encode_frame(&ServerMessage::Snapshot(snapshot))
        .unwrap()
        .len();
    assert!(
        frame_len < 64 * 1024,
        "typical snapshot frame {frame_len} bytes should be under 64 KiB"
    );

    send_request(
        &mut stream,
        1,
        Command::ActivateWorkspace { workspace_id: 10 },
    );
    // Only the previously active workspace (1) and the new active workspace (10) emit updates.
    assert_eq!(
        read_msg(&mut stream),
        ServerMessage::WorkspaceUpdated {
            workspace: workspace(1, "1", false),
        }
    );
    assert_eq!(
        read_msg(&mut stream),
        ServerMessage::WorkspaceUpdated {
            workspace: workspace(10, "10", true),
        }
    );
    assert_eq!(expect_response(&mut stream), Response::ok(1));
}

#[test]
fn bind_from_env_fails_without_valid_runtime_dir_or_succeeds() {
    // Uses the ambient environment; only asserts the API never falls back to a
    // shared location. When XDG_RUNTIME_DIR is unset/empty/invalid it must error.
    match foxycat_ipc::runtime_dir_from_env() {
        Err(_) => {
            assert!(matches!(
                IpcServer::bind_from_env(),
                Err(foxycat_ipc::BindError::RuntimeDir(_))
            ));
        }
        Ok(path) => {
            // Ambient environment has a usable runtime dir; skip binding there to
            // avoid touching the real session socket, just assert it is absolute.
            assert!(path.is_absolute());
        }
    }
}

#[test]
fn runtime_subdir_path_helpers_are_consistent() {
    let dir = tempfile::tempdir().unwrap();
    let server = IpcServer::bind(dir.path()).unwrap();
    assert_eq!(
        server.socket_path().parent().unwrap(),
        dir.path().join("foxycat").as_path()
    );
    assert_eq!(server.socket_path().file_name().unwrap(), "wm.sock");
    let _ = Path::new("/tmp");
}
