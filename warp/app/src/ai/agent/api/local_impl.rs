//! Local (cloud-free) transport for agent mode, backed by the top-level
//! `warp-agent-engine` crate in `agent/` at the repo root.
//!
//! Enabled by `WARP_AGENT_LOCAL=1` + `WARP_AGENT_DATABASE_URL` (the DBOS
//! system-database Postgres URL; in this repo the embedded tursopg server
//! from `server/src/embedded_stack.rs` serves it). When on, a Cmd-Enter
//! submit in Warp's input editor still flows through the normal
//! `ai_controller` path, but `generate_multi_agent_output` routes here
//! instead of Warp's cloud multi-agent endpoint. Chat only: no tools.
//!
//! Durability: each turn is a DBOS workflow (see `agent/src/durable.rs`)
//! with deterministic id `warp-agent-{conversation_id}-{request_id}`.
//! This shim starts/joins that workflow and forwards its durable token
//! stream into Warp `ResponseEvent`s:
//! `Init` -> `CreateTask` (new conversations only) -> user-query echo ->
//! `AgentOutput` message + `AppendToMessageContent` deltas -> `Finished`.
//! Cancelling here stops forwarding only; the workflow keeps running and
//! its reply stays in the DBOS stream, resumable by offset.

use std::sync::Arc;
use std::time::SystemTime;

use prost_types::FieldMask;
use tokio::sync::OnceCell;
use uuid::Uuid;
use warp_agent_engine::{AgentService, ChatMessage, ChatTurnInput, TokenDelta};
use warp_multi_agent_api::client_action::{AddMessagesToTask, AppendToMessageContent, CreateTask};
use warp_multi_agent_api::message::{AgentOutput, Message as MessageKind, UserQuery};
use warp_multi_agent_api::response_event::stream_finished;
use warp_multi_agent_api::{self as api, client_action, Message, Task};

use super::{Event, RequestParams, ResponseStream};
use crate::ai::agent::AIAgentInput;

const AGENT_OUTPUT_TEXT_PATH: &str = "agent_output.text";

static AGENT_SERVICE: OnceCell<Result<Arc<AgentService>, String>> = OnceCell::const_new();

/// Process-wide launched DBOS service, initialized on first local turn.
async fn agent_service() -> Result<Arc<AgentService>, String> {
    AGENT_SERVICE
        .get_or_init(|| async {
            let url = std::env::var("WARP_AGENT_DATABASE_URL").map_err(|_| {
                "WARP_AGENT_LOCAL=1 but WARP_AGENT_DATABASE_URL is unset \
                 (set it to the DBOS Postgres URL, e.g. the embedded tursopg \
                 instance from server/src/embedded_stack.rs)"
                    .to_owned()
            })?;
            AgentService::launch(url)
                .await
                .map(Arc::new)
                .map_err(|e| format!("failed to launch DBOS agent service: {e}"))
        })
        .await
        .clone()
}

/// The text of the first user query in `input`, if this request has one.
pub(crate) fn user_query_text(input: &[AIAgentInput]) -> Option<String> {
    input.iter().find_map(|input| match input {
        AIAgentInput::UserQuery { query, .. } => Some(query.clone()),
        _ => None,
    })
}

/// Rebuild chat history from the conversation tasks Warp already tracks:
/// user queries become `user` turns, agent text outputs become `assistant` turns.
fn history_from_tasks(tasks: &[Task]) -> Vec<ChatMessage> {
    let mut history = Vec::new();
    for task in tasks {
        for message in &task.messages {
            match &message.message {
                Some(MessageKind::UserQuery(query)) if !query.query.trim().is_empty() => {
                    history.push(ChatMessage::user(query.query.clone()));
                }
                Some(MessageKind::AgentOutput(output)) if !output.text.trim().is_empty() => {
                    history.push(ChatMessage::assistant(output.text.clone()));
                }
                _ => {}
            }
        }
    }
    history
}

struct LocalState {
    phase: Phase,
    task_id: String,
    request_id: String,
    conversation_id: String,
    query: String,
    open_message_id: Option<String>,
    reader: Option<dbos::StreamReader<TokenDelta>>,
    next_index: u64,
    pending_error_text: Option<String>,
    emit_create_task: bool,
    cancellation_rx: futures::channel::oneshot::Receiver<()>,
}

#[derive(Clone, Copy)]
enum Phase {
    Init,
    CreateTask,
    UserQuery,
    Tokens,
    ErrorText,
    Finished,
    Done,
}

fn new_message(task_id: &str, request_id: &str, kind: MessageKind) -> Message {
    Message {
        id: Uuid::new_v4().to_string(),
        task_id: task_id.to_owned(),
        request_id: request_id.to_owned(),
        timestamp: Some(prost_types::Timestamp::from(SystemTime::now())),
        message: Some(kind),
        ..Default::default()
    }
}

fn actions_event(actions: Vec<api::ClientAction>) -> Event {
    Ok(api::ResponseEvent {
        r#type: Some(api::response_event::Type::ClientActions(
            api::response_event::ClientActions { actions },
        )),
    })
}

fn action(action: client_action::Action) -> api::ClientAction {
    api::ClientAction { action: Some(action) }
}

fn finished_event() -> Event {
    Ok(api::ResponseEvent {
        r#type: Some(api::response_event::Type::Finished(
            api::response_event::StreamFinished {
                reason: Some(stream_finished::Reason::Done(stream_finished::Done {})),
                conversation_usage_metadata: None,
                token_usage: vec![],
                ..Default::default()
            },
        )),
    })
}

async fn next_event(mut state: LocalState) -> Option<(Event, LocalState)> {
    loop {
        let result = match state.phase {
            Phase::Init => {
                state.phase = Phase::CreateTask;
                Some((
                    Ok(api::ResponseEvent {
                        r#type: Some(api::response_event::Type::Init(
                            api::response_event::StreamInit {
                                request_id: state.request_id.clone(),
                                conversation_id: state.conversation_id.clone(),
                                run_id: String::new(),
                            },
                        )),
                    }),
                    state,
                ))
            }
            Phase::CreateTask => {
                state.phase = Phase::UserQuery;
                if state.emit_create_task {
                    // Fresh conversations need the root task created before
                    // messages can be added to it.
                    Some((
                        actions_event(vec![action(client_action::Action::CreateTask(CreateTask {
                            task: Some(Task {
                                id: state.task_id.clone(),
                                ..Default::default()
                            }),
                        }))]),
                        state,
                    ))
                } else {
                    // Existing task already lives in the client model; loop
                    // straight into the user-query echo.
                    continue;
                }
            }
            Phase::UserQuery => {
                state.phase = if state.pending_error_text.is_some() {
                    Phase::ErrorText
                } else {
                    Phase::Tokens
                };
                let message = new_message(
                    &state.task_id,
                    &state.request_id,
                    MessageKind::UserQuery(UserQuery {
                        query: state.query.clone(),
                        ..Default::default()
                    }),
                );
                Some((
                    actions_event(vec![action(client_action::Action::AddMessagesToTask(
                        AddMessagesToTask {
                            task_id: state.task_id.clone(),
                            messages: vec![message],
                        },
                    ))]),
                    state,
                ))
            }
            Phase::Tokens => {
                // Stop forwarding on UI cancel; the DBOS workflow itself
                // keeps running durably (see module docs).
                if state.cancellation_rx.try_recv().is_ok() {
                    state.phase = Phase::Finished;
                    return Some((finished_event(), state));
                }
                let reader = state.reader.as_mut().expect("Tokens phase has a reader");
                match reader.next().await {
                    Ok(Some(delta)) => {
                        if delta.index < state.next_index {
                            // Step retry after a crash republished tokens
                            // from index 0; skip ones already forwarded.
                            continue;
                        }
                        state.next_index = delta.index + 1;
                        let event = match &state.open_message_id {
                            None => {
                                let message = new_message(
                                    &state.task_id,
                                    &state.request_id,
                                    MessageKind::AgentOutput(AgentOutput { text: delta.text }),
                                );
                                state.open_message_id = Some(message.id.clone());
                                actions_event(vec![action(
                                    client_action::Action::AddMessagesToTask(AddMessagesToTask {
                                        task_id: state.task_id.clone(),
                                        messages: vec![message],
                                    }),
                                )])
                            }
                            Some(message_id) => {
                                actions_event(vec![action(
                                    client_action::Action::AppendToMessageContent(
                                        AppendToMessageContent {
                                            task_id: state.task_id.clone(),
                                            message: Some(Message {
                                                id: message_id.clone(),
                                                task_id: state.task_id.clone(),
                                                request_id: state.request_id.clone(),
                                                message: Some(MessageKind::AgentOutput(
                                                    AgentOutput { text: delta.text },
                                                )),
                                                ..Default::default()
                                            }),
                                            mask: Some(FieldMask {
                                                paths: vec![AGENT_OUTPUT_TEXT_PATH.to_owned()],
                                            }),
                                        },
                                    ),
                                )])
                            }
                        };
                        Some((event, state))
                    }
                    Ok(None) => {
                        state.phase = Phase::Finished;
                        Some((finished_event(), state))
                    }
                    Err(error) => {
                        state.pending_error_text =
                            Some(format!("warp-agent stream error: {error}"));
                        state.phase = Phase::ErrorText;
                        continue;
                    }
                }
            }
            Phase::ErrorText => {
                state.phase = Phase::Finished;
                let text = state.pending_error_text.take().unwrap_or_default();
                let message = new_message(
                    &state.task_id,
                    &state.request_id,
                    MessageKind::AgentOutput(AgentOutput { text }),
                );
                Some((
                    actions_event(vec![action(client_action::Action::AddMessagesToTask(
                        AddMessagesToTask {
                            task_id: state.task_id.clone(),
                            messages: vec![message],
                        },
                    ))]),
                    state,
                ))
            }
            Phase::Finished => {
                state.phase = Phase::Done;
                Some((finished_event(), state))
            }
            Phase::Done => None,
        };
        return result;
    }
}

/// Stream a chat-only reply from the local DBOS engine as Warp `ResponseEvent`s.
/// Caller checks `Config::local_routing_enabled()` and that a user query exists.
pub async fn generate_local_agent_output(
    params: RequestParams,
    cancellation_rx: futures::channel::oneshot::Receiver<()>,
) -> ResponseStream {
    let query = user_query_text(&params.input).unwrap_or_default();
    let is_new_conversation = params.tasks.is_empty();
    let task_id = params
        .tasks
        .first()
        .map(|task| task.id.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let conversation_id = params
        .conversation_token
        .as_ref()
        .map(|token| token.as_str().to_owned())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let request_id = Uuid::new_v4().to_string();

    let mut history = history_from_tasks(&params.tasks);
    // The tasks snapshot should not contain the in-flight query yet, but
    // guard against echoing it twice if Warp's snapshot changes.
    if history
        .last()
        .is_some_and(|last| last.role == "user" && last.content.trim() == query.trim())
    {
        history.pop();
    }
    history.push(ChatMessage::user(query.clone()));

    let (reader, pending_error_text) = match agent_service().await {
        Ok(service) => {
            let input = ChatTurnInput {
                conversation_id: conversation_id.clone(),
                request_id: request_id.clone(),
                history,
            };
            match service.run_turn(input).await {
                // The handle is dropped on purpose: the workflow is durable
                // and detachable; the stream reader is the live contract.
                Ok((_handle, reader)) => (Some(reader), None),
                Err(error) => (None, Some(format!("warp-agent error: {error}"))),
            }
        }
        Err(error) => (None, Some(format!("warp-agent error: {error}"))),
    };

    let state = LocalState {
        phase: Phase::Init,
        task_id,
        request_id,
        conversation_id,
        query,
        open_message_id: None,
        reader,
        next_index: 0,
        pending_error_text,
        emit_create_task: is_new_conversation,
        cancellation_rx,
    };

    Box::pin(futures_util::stream::unfold(state, next_event))
}

#[cfg(test)]
#[path = "local_impl_tests.rs"]
mod tests;
