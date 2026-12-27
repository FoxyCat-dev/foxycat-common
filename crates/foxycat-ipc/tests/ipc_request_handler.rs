use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use foxycat_ipc::{
    ClientMessage, Command, IpcServer, PROTOCOL_VERSION, RequestHandler, Response, ServerHandle,
    ServerMessage, ToplevelInfo, WorkspaceInfo, error_codes, read_frame, read_message, write_frame,
    write_message,
};

struct RecordingHandler {
    handle: Mutex<Option<ServerHandle>>,
    calls: AtomicUsize,
}

impl RequestHandler for RecordingHandler {
    fn handle_request(&self, request_id: u64, command: Command) -> Response {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match command {
            Command::FocusToplevel { toplevel_id } => {
                if let Some(handle) = self.handle.lock().unwrap().as_ref() {
                    handle.set_focus(Some(toplevel_id));
                }
                Response::ok(request_id)
            }
            Command::ActivateWorkspace { workspace_id } => Response::error(
                request_id,
                "custom_error",
                format!("custom workspace error {workspace_id}"),
            ),
            _ => Response::ok(request_id),
        }
    }
}

#[test]
fn custom_request_handler_receives_known_commands_and_broadcasts_before_response() {
    let dir = tempfile::tempdir().unwrap();
    let handler = std::sync::Arc::new(RecordingHandler {
        handle: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    let server = IpcServer::bind_with_handler(dir.path(), handler.clone()).unwrap();
    let handle = server.handle();
    *handler.handle.lock().unwrap() = Some(handle.clone());

    handle.upsert_workspace(WorkspaceInfo {
        id: 1,
        name: "1".into(),
        active: true,
    });
    handle.upsert_toplevel(ToplevelInfo {
        id: 42,
        app_id: "foxycat-terminal".into(),
        title: "Terminal".into(),
        workspace_id: Some(1),
    });

    let mut client = std::os::unix::net::UnixStream::connect(server.socket_path()).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write_message(
        &mut client,
        &ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "test".into(),
            client_version: "0.1.0".into(),
        },
    )
    .unwrap();
    assert!(matches!(
        read_message::<_, ServerMessage>(&mut client).unwrap(),
        Some(ServerMessage::Welcome { .. })
    ));
    assert!(matches!(
        read_message::<_, ServerMessage>(&mut client).unwrap(),
        Some(ServerMessage::Snapshot(_))
    ));

    // Known command: handler runs, mutates/broadcasts via ServerHandle, then the
    // server sends the response returned by the handler.
    write_message(
        &mut client,
        &ClientMessage::Request {
            request_id: 1,
            command: Command::FocusToplevel { toplevel_id: 42 },
        },
    )
    .unwrap();
    let Some(ServerMessage::FocusChanged {
        toplevel_id: Some(42),
    }) = read_message(&mut client).unwrap()
    else {
        panic!("expected focus_changed event first");
    };
    let Some(ServerMessage::Response(response)) = read_message(&mut client).unwrap() else {
        panic!("expected response");
    };
    assert_eq!(response, Response::ok(1));
    assert_eq!(handler.calls.load(Ordering::SeqCst), 1);

    // Custom error response from handler (built-in invalid_id logic is bypassed).
    write_message(
        &mut client,
        &ClientMessage::Request {
            request_id: 2,
            command: Command::ActivateWorkspace { workspace_id: 99 },
        },
    )
    .unwrap();
    let Some(ServerMessage::Response(response)) = read_message(&mut client).unwrap() else {
        panic!("expected response");
    };
    assert!(!response.ok);
    assert_eq!(response.error.unwrap().code, "custom_error");
    assert_eq!(handler.calls.load(Ordering::SeqCst), 2);

    // Unknown command types are answered by the server and never reach the handler.
    write_frame(
        &mut client,
        br#"{"type":"request","request_id":3,"command":{"type":"warp_drive"}}"#,
    )
    .unwrap();
    let Some(ServerMessage::Response(response)) = read_message(&mut client).unwrap() else {
        panic!("expected response");
    };
    assert!(!response.ok);
    assert_eq!(response.error.unwrap().code, error_codes::UNKNOWN_COMMAND);
    assert_eq!(handler.calls.load(Ordering::SeqCst), 2);

    // Connection remains usable and handler is still invoked (focus is
    // already 42, so no event is broadcast; only the response arrives).
    write_message(
        &mut client,
        &ClientMessage::Request {
            request_id: 4,
            command: Command::FocusToplevel { toplevel_id: 42 },
        },
    )
    .unwrap();
    let Some(ServerMessage::Response(response)) = read_message(&mut client).unwrap() else {
        panic!("expected response");
    };
    assert_eq!(response, Response::ok(4));
    assert_eq!(handler.calls.load(Ordering::SeqCst), 3);

    // Break the test-only reference cycle before dropping the server.
    *handler.handle.lock().unwrap() = None;
    drop(server);
    let _ = read_frame(&mut client);
}
