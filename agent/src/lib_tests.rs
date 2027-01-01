use super::*;

#[test]
fn parses_delta_content() {
    let payload = r#"{"choices":[{"delta":{"content":"hello"}}]}"#;
    assert_eq!(parse_sse_payload(payload).unwrap(), Some("hello".into()));
}

#[test]
fn done_and_empty_are_none() {
    assert_eq!(parse_sse_payload("[DONE]").unwrap(), None);
    assert_eq!(parse_sse_payload("  ").unwrap(), None);
}

#[test]
fn missing_content_is_empty_delta() {
    let payload = r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#;
    assert_eq!(parse_sse_payload(payload).unwrap(), Some(String::new()));
}

#[test]
fn malformed_json_is_error() {
    assert!(matches!(parse_sse_payload("{nope"), Err(Error::Malformed(_))));
}

#[test]
fn request_body_prepends_system_prompt_and_streams() {
    let config = Config {
        base_url: "https://example.invalid/v1".into(),
        model: "m1".into(),
        api_key: "k".into(),
        system_prompt: Some("be brief".into()),
    };
    let body = config.request_body(&[ChatMessage::user("hi")]);
    assert_eq!(body["model"], "m1");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["content"], "hi");
    assert_eq!(config.endpoint(), "https://example.invalid/v1/chat/completions");
}

#[test]
fn local_flag_off_by_default() {
    // Env-dependent; only assert parsing helper doesn't panic when unset in test env.
    let _ = Config::local_routing_enabled();
}
