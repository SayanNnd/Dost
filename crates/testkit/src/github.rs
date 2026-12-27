//! An imitation of GitHub's MCP server with one repository, asha/shop. Issue 30 has two comments, and the newer one corrects the older one.
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use tokio::{io::BufReader, net::TcpListener, task::AbortHandle};

use crate::{http, sleep};

pub const TOKEN: &str = "github_pat_test";
pub const ISSUE: &str = "https://github.com/asha/shop/issues/30";

#[derive(Default)]
pub struct State {
    /// The tool and the method of each call, in order.
    pub calls: Vec<String>,
    /// How long every answer takes, in milliseconds.
    pub delay_ms: u64,
}

pub struct Mock {
    pub url: String,
    state: Arc<Mutex<State>>,
    server: AbortHandle,
}

impl Mock {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp/", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let server = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = http::read(&mut stream).await else { return };
                    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                    let wait = {
                        let mut state = state.lock().unwrap();
                        if body["method"] == "tools/call" {
                            let call = [&body["params"]["name"], &body["params"]["arguments"]["method"]].map(|part| part.as_str().unwrap_or_default());
                            state.calls.push(call.join(" ").trim().to_owned());
                        }
                        state.delay_ms
                    };
                    sleep(wait).await;
                    let status = if request.headers.get("authorization").is_some_and(|token| token == &format!("Bearer {TOKEN}")) { 200 } else { 401 };
                    let answer = json!({ "jsonrpc": "2.0", "id": body["id"], "result": result(&body) });
                    http::write(&mut stream, http::Response { status, kind: "application/json", body: answer.to_string().into_bytes() }).await;
                });
            }
        });
        Self { url, state, server: server.abort_handle() }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn result(body: &Value) -> Value {
    let text = |names: &[&str]| names.iter().map(|name| ((*name).to_owned(), json!({ "type": "string" }))).collect::<serde_json::Map<_, _>>();
    let tool = |name: &str, names: &[&str]| json!({ "name": name, "annotations": { "readOnlyHint": true }, "inputSchema": { "type": "object", "properties": text(names) } });
    if body["method"] == "tools/list" {
        return json!({ "tools": [
            tool("get_me", &[]),
            tool("issue_read", &["method", "owner", "repo", "issue_number", "page", "perPage"]),
            tool("list_issues", &["owner", "repo", "state", "orderBy", "direction", "perPage", "fields"]),
        ] });
    }
    let comment = |n: u8, text: &str| json!({ "body": text, "created_at": format!("2026-12-2{n}T09:00:00Z"), "html_url": format!("{ISSUE}#issuecomment-{n}"), "user": { "login": "om" } });
    let args = &body["params"]["arguments"];
    let good = |value: Value| json!({ "structuredContent": value, "content": [], "resultType": "complete" });
    match (body["params"]["name"].as_str().unwrap_or_default(), args["method"].as_str().unwrap_or_default()) {
        ("get_me", _) => good(json!({ "login": "asha" })),
        ("list_issues", _) => good(json!({ "issues": [], "totalCount": 0 })),
        ("issue_read", "get") if args["issue_number"] == 30 => good(json!({ "issue": {
            "number": 30, "title": "Wrong total", "state": "open", "body": "The total is wrong.", "comments": 2,
            "html_url": ISSUE, "updated_at": "2026-12-26T09:00:00Z", "user": { "login": "asha" },
        } })),
        ("issue_read", "get_comments") => {
            good(json!({ "comments": [comment(5, "The tax line is still open."), comment(6, "The tax line is done. Only the release note is left.")] }))
        }
        _ => json!({ "isError": true, "content": [{ "type": "text", "text": "failed to get issue: 404 Not Found" }] }),
    }
}
