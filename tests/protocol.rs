#![allow(clippy::unwrap_used)]

use std::io::Cursor;

use homepanel_protocol::{
    FrameError, Password, Request, RequestEnvelope, SessionToken, read_frame, write_frame,
};

#[tokio::test]
async fn a_request_survives_the_trip() {
    let envelope = RequestEnvelope {
        session: Some(SessionToken::new("token".to_owned())),
        client_address: [192, 0, 2, 1].into(),
        is_background: false,
        request: Request::EndSession { id: 7 },
    };
    let mut bytes = Vec::new();

    write_frame(&mut bytes, &envelope).await.unwrap();
    let received: RequestEnvelope = read_frame(&mut Cursor::new(bytes)).await.unwrap();

    assert_eq!(received.session.unwrap().expose(), "token");
    assert!(matches!(received.request, Request::EndSession { id: 7 }));
}

#[tokio::test]
async fn an_oversized_frame_is_refused_before_it_is_read() {
    let mut bytes = Cursor::new(u32::MAX.to_be_bytes().to_vec());

    let result: Result<RequestEnvelope, _> = read_frame(&mut bytes).await;

    assert!(matches!(result, Err(FrameError::TooLarge)));
}

#[test]
fn an_unknown_request_is_refused() {
    let result = serde_json::from_str::<Request>(r#"{"type":"run_command","command":"id"}"#);

    assert!(result.is_err());
}

#[test]
fn secrets_are_hidden_from_debug_output() {
    let request = Request::SignIn {
        username: "someone".to_owned(),
        password: Password::new("hunter2".to_owned()),
    };

    let output = format!("{request:?} {:?}", SessionToken::new("abc123".to_owned()));

    assert!(!output.contains("hunter2"));
    assert!(!output.contains("abc123"));
}
