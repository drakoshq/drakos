use drakos_core::ipc::{
    ClientKind, FrameError, MAX_FRAME, PROTOCOL, Request, body_len, decode, encode,
};

#[test]
fn round_trips_hello() {
    let req = Request::Hello {
        client: ClientKind::Cli,
        client_version: "0.0.1".into(),
        protocol: PROTOCOL,
    };
    let bytes = encode(&req).unwrap();
    let len = body_len(bytes[..4].try_into().unwrap()).unwrap();
    assert_eq!(len, bytes.len() - 4);
    assert_eq!(decode::<Request>(&bytes[4..]).unwrap(), req);
}

#[test]
fn wire_format_is_tagged_snake_case() {
    assert_eq!(
        &encode(&Request::Status {}).unwrap()[4..],
        br#"{"type":"status"}"#
    );
}

#[test]
fn rejects_oversized_frame() {
    assert_eq!(
        body_len(((MAX_FRAME + 1) as u32).to_le_bytes()),
        Err(FrameError::TooLarge)
    );
    assert_eq!(body_len(u32::MAX.to_le_bytes()), Err(FrameError::TooLarge));
}

#[test]
fn rejects_empty_frame() {
    assert_eq!(body_len(0u32.to_le_bytes()), Err(FrameError::Empty));
}

#[test]
fn decode_error_never_contains_payload() {
    let bodies: [&[u8]; 4] = [
        br#"{"type":"status","x":"SECRET123"}"#,
        br#"{"type":"SECRET123"}"#,
        b"SECRET123",
        br#"{"type":"hello","client":"SECRET123"}"#,
    ];
    for body in bodies {
        let err = decode::<Request>(body).unwrap_err();
        assert_eq!(err, FrameError::Malformed);
        assert!(!format!("{err} {err:?}").contains("SECRET123"));
    }
}

#[test]
fn app_id_is_drakos() {
    assert_eq!(drakos_core::APP_ID, "drakos");
}

// ---- Agent messages --------------------------------------------------------

use drakos_core::ipc::{ErrorCode, Response, SecretText, TaskState};

fn add(value: &str) -> Request {
    Request::AddSecret {
        agent: "claude-code".into(),
        project: "acme".into(),
        env: "development".into(),
        name: "RESEND_API_KEY".into(),
        value: SecretText::new(value.into()),
        source: Some("resend.com".into()),
    }
}

#[test]
fn add_secret_round_trips_and_hides_the_value_in_debug() {
    let req = add("re_DO_NOT_SHOW");
    let bytes = encode(&req).unwrap();
    assert_eq!(decode::<Request>(&bytes[4..]).unwrap(), req);
    let shown = format!("{req:?}");
    assert!(!shown.contains("DO_NOT_SHOW"), "{shown}");
    assert!(shown.contains("[redacted]"));
}

#[test]
fn agent_wire_format() {
    assert_eq!(
        &encode(&Request::TaskStatus {
            agent: "a".into(),
            task_id: "00".into()
        })
        .unwrap()[4..],
        br#"{"type":"task_status","agent":"a","task_id":"00"}"#
    );
    assert_eq!(
        &encode(&Response::Task {
            task_id: "ab".into(),
            status: TaskState::NeedsYou
        })
        .unwrap()[4..],
        br#"{"type":"task","task_id":"ab","status":"needs_you"}"#
    );
    assert_eq!(
        &encode(&Response::Error {
            code: ErrorCode::RunOff
        })
        .unwrap()[4..],
        br#"{"type":"error","code":"run_off"}"#
    );
}

#[test]
fn bad_agent_frames_never_quote_the_value() {
    let bodies: [&[u8]; 3] = [
        br#"{"type":"add_secret","agent":"a","project":"p","env":"e","name":"N","value":7,"source":"SECRET123"}"#,
        br#"{"type":"add_secret","agent":"a","value":"SECRET123","extra":1}"#,
        br#"{"type":"run","agent":"a","project":"p","env":"e","command":["SECRET123"]}"#,
    ];
    for body in bodies {
        let err = decode::<Request>(body).unwrap_err();
        assert!(!format!("{err} {err:?}").contains("SECRET123"));
    }
}

#[test]
fn every_error_code_has_a_fixed_message() {
    use drakos_core::agent::InputError;
    for e in [
        InputError::BadName,
        InputError::BadEnv,
        InputError::BadProject,
        InputError::BadValue,
        InputError::BadSite,
        InputError::BadNote,
        InputError::BadNames,
        InputError::BadCommand,
        InputError::BadTask,
    ] {
        let code = ErrorCode::from(e);
        assert_eq!(code.message(), e.to_string());
    }
    assert_eq!(ErrorCode::RunOff.message(), "Run commands is off in Drakos");
    assert_eq!(ErrorCode::Locked.message(), "Drakos is locked");
}
