use super::*;

fn task_with(messages: Vec<Message>) -> Task {
    Task { id: "t1".into(), messages, ..Default::default() }
}

fn message(kind: MessageKind) -> Message {
    Message { id: Uuid::new_v4().to_string(), message: Some(kind), ..Default::default() }
}

#[test]
fn history_maps_user_and_assistant_turns_and_skips_empty() {
    let tasks = vec![task_with(vec![
        message(MessageKind::UserQuery(UserQuery { query: "hi".into(), ..Default::default() })),
        message(MessageKind::AgentOutput(AgentOutput { text: "hello".into() })),
        message(MessageKind::AgentOutput(AgentOutput { text: "  ".into() })),
        message(MessageKind::UserQuery(UserQuery { query: "again?".into(), ..Default::default() })),
    ])];
    let history = history_from_tasks(&tasks);
    assert_eq!(history.len(), 3);
    assert_eq!((history[0].role.as_str(), history[0].content.as_str()), ("user", "hi"));
    assert_eq!((history[1].role.as_str(), history[1].content.as_str()), ("assistant", "hello"));
    assert_eq!(history[2].content, "again?");
}
