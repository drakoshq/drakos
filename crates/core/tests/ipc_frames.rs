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
