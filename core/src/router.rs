//! `/api/v1/...` routes (port of `router.mojo`).

use crate::dispatch::Dispatcher;
use crate::jsonlite::{bool_field, string_field};
use crate::runs::RunStore;

const PREFIX: &str = "/api/v1/";

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub fn route(
    store: &mut RunStore,
    dispatcher: &mut dyn Dispatcher,
    method: &str,
    path: &str,
    body: &str,
    agent_id: &str,
) -> Reply {
    let Some(rest) = path.strip_prefix(PREFIX) else {
        return Reply {
            status: 404,
            body: r#"{"error":"not found"}"#.to_string(),
        };
    };

    if method == "POST" && rest == "agent/run" {
        let prompt = string_field(body, "prompt");
        let mut title = string_field(body, "title");
        if title.is_empty() {
            title = prompt.clone();
        }
        let repo = string_field(body, "repo");
        let parent = string_field(body, "parent_run_id");
        let run_id = store.create(&prompt, &title, &repo, &parent);
        if !dispatcher.dispatch(&run_id, &prompt, &title, &repo, "") {
            store.finish(&run_id, false, "could not start the RWX dispatch");
        }
        return Reply {
            status: 200,
            body: format!(
                r#"{{"task_id":"{run_id}","run_id":"{run_id}","at_capacity":false}}"#
            ),
        };
    }

    if method == "POST"
        && rest.starts_with("agent/tasks/")
        && rest.ends_with("/cancel")
    {
        let cid = rest
            .strip_prefix("agent/tasks/")
            .and_then(|s| s.strip_suffix("/cancel"))
            .unwrap_or("");
        let Some(i) = store.find(cid) else {
            return Reply {
                status: 404,
                body: r#"{"error":"run not found"}"#.to_string(),
            };
        };
        if !store.runs[i].is_terminal() {
            let link = &store.runs[i].session_link;
            if !link.is_empty() {
                if let Some(rwx_id) = link.rsplit('/').next() {
                    if !rwx_id.is_empty() {
                        dispatcher.cancel(rwx_id);
                    }
                }
            }
            store.cancel(cid);
        }
        return Reply {
            status: 200,
            body: "\"cancelled\"".to_string(),
        };
    }

    if method == "GET" && (rest == "agent/runs" || rest.starts_with("agent/runs?")) {
        let mut runs = String::new();
        let n = store.runs.len();
        for k in 0..n {
            if k > 0 {
                runs.push(',');
            }
            runs.push_str(&store.run_json(n - 1 - k));
        }
        return Reply {
            status: 200,
            body: format!(
                r#"{{"runs":[{runs}],"page_info":{{"has_next_page":false,"next_cursor":null}}}}"#
            ),
        };
    }

    if method == "PATCH" && rest.contains("/event-sequence") {
        return Reply {
            status: 200,
            body: "{}".to_string(),
        };
    }

    if method == "POST" && rest.ends_with("/followups") {
        let fid = rest
            .strip_prefix("agent/runs/")
            .and_then(|s| s.strip_suffix("/followups"))
            .unwrap_or("");
        let Some(i) = store.find(fid) else {
            return Reply {
                status: 404,
                body: r#"{"error":"run not found"}"#.to_string(),
            };
        };
        if !store.runs[i].is_terminal() {
            return Reply {
                status: 409,
                body: r#"{"error":"run is still in progress"}"#.to_string(),
            };
        }
        let message = string_field(body, "message");
        let frepo = store.runs[i].repo.clone();
        let ftitle = store.runs[i].title.clone();
        store.requeue(fid);
        let checkout = format!("agent/{fid}");
        if !dispatcher.dispatch(fid, &message, &ftitle, &frepo, &checkout) {
            store.finish(fid, false, "could not start the RWX dispatch");
        }
        return Reply {
            status: 200,
            body: "{}".to_string(),
        };
    }

    if method == "GET" && rest.starts_with("agent/runs/") {
        let run_id = rest.strip_prefix("agent/runs/").unwrap_or("");
        let Some(i) = store.find(run_id) else {
            return Reply {
                status: 404,
                body: r#"{"error":"run not found"}"#.to_string(),
            };
        };
        return Reply {
            status: 200,
            body: store.run_json(i),
        };
    }

    if method == "POST" && rest.starts_with("harness-support/") {
        let op = rest.strip_prefix("harness-support/").unwrap_or("");
        if op == "notify-user" || op == "report-artifact" {
            store.start(agent_id);
            if op == "notify-user" {
                store.set_session_link(agent_id, &string_field(body, "session_link"));
            } else {
                store.add_artifact(agent_id, body.trim());
            }
            return Reply {
                status: 200,
                body: "{}".to_string(),
            };
        }
        if op == "terminal-output" {
            store.start(agent_id);
            store.add_terminal(agent_id, &string_field(body, "text"));
            return Reply {
                status: 200,
                body: "{}".to_string(),
            };
        }
        if op == "finish-task" {
            store.finish(
                agent_id,
                bool_field(body, "success", false),
                &string_field(body, "summary"),
            );
            return Reply {
                status: 200,
                body: "{}".to_string(),
            };
        }
        if op == "report-shutdown" {
            if body.contains("\"error\"") {
                store.finish(agent_id, false, &string_field(body, "message"));
            }
            return Reply {
                status: 200,
                body: "{}".to_string(),
            };
        }
    }

    Reply {
        status: 404,
        body: r#"{"error":"not found"}"#.to_string(),
    }
}