//! An imitation of Sarvam Managed Agents. It counts how often an agent really worked, and it can lose answers or be away.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
};

use serde_json::{Value, json};
use tokio::{io::BufReader, net::TcpListener, task::AbortHandle};

use crate::http;

#[derive(Default)]
pub struct State {
    /// What the agent says, one for each question.
    pub answers: VecDeque<String>,
    /// How often the status is "in_progress" before the end.
    pub waits: usize,
    /// How it ends. Empty is "completed".
    pub end: String,
    pub usage: Value,
    /// The next requests end without an answer, but the work is done.
    pub lose: usize,
    /// Nothing arrives.
    pub offline: bool,
    /// All requests, such as "POST /v2/agents".
    pub calls: Vec<String>,
    /// The bodies of the questions that arrived, also the ones that came twice.
    pub questions: Vec<Value>,
    /// The agents and conversations that are there now.
    pub alive: HashSet<String>,
    /// How often an agent worked.
    pub runs: usize,
    pub stopped: bool,
    seen: HashMap<String, String>,
    said: HashMap<String, String>,
    made: usize,
}

pub struct Mock {
    pub url: String,
    state: Arc<Mutex<State>>,
    server: AbortHandle,
}

fn answer(state: &mut State, request: &http::Request) -> (u16, Value) {
    let head = |name: &str| request.headers.get(name).map(String::as_str).unwrap_or_default();
    if head("authorization") != "Bearer test-key" || head("x-panja-origin") != "managed_agents" {
        return (401, json!({ "error": { "code": "CHAT_UNAUTHORIZED", "message": "no" } }));
    }
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let parts: Vec<&str> = request.path.trim_start_matches('/').split('/').collect();
    let mut make = |kind: &str| {
        state.made += 1;
        let id = format!("{kind}-{}", state.made);
        state.alive.insert(id.clone());
        (201, json!({ "id": id }))
    };
    match (request.method.as_str(), parts.as_slice()) {
        ("POST", ["v2", "agents"]) => make("agent"),
        ("POST", ["v1", "conversations"]) => make("talk"),
        ("POST", ["v2", "agents", id, "versions" | "deploy"]) if state.alive.contains(*id) => (200, json!({})),
        ("DELETE", ["v2", "agents", id] | ["v1", "conversations", id]) => (if state.alive.remove(*id) { 204 } else { 404 }, json!({})),
        ("POST", ["v1", "conversations", _, "stop"]) => {
            state.stopped = true;
            (200, json!({}))
        }
        ("POST", ["v1", "responses"]) => {
            state.questions.push(body.clone());
            let message = body["message"]["id"].as_str().unwrap_or_default().to_owned();
            let known = state.seen.get(&message).cloned();
            let response = known.clone().unwrap_or_else(|| {
                state.runs += 1;
                let response = format!("run-{}", state.runs);
                state.seen.insert(message, response.clone());
                state.said.insert(response.clone(), state.answers.pop_front().unwrap_or_default());
                response
            });
            (202, json!({ "conversationId": body["id"], "responseId": response, "status": "in_progress", "duplicate": known.is_some() }))
        }
        ("GET", ["v1", "conversations", _, "responses", id, "status"]) if state.said.contains_key(*id) => {
            let status = if state.waits > 0 {
                state.waits -= 1;
                "in_progress"
            } else if state.end.is_empty() {
                "completed"
            } else {
                &state.end
            };
            (200, json!({ "status": status, "usage": state.usage }))
        }
        ("GET", ["v1", "conversations", _, "responses", id]) if state.said.contains_key(*id) => {
            let words = |text: &str| json!([{ "type": "reasoning", "text": "Hm." }, { "type": "text", "text": text }]);
            (200, json!({ "output": [{ "role": "user", "parts": words("the job") }, { "role": "assistant", "parts": words(&state.said[*id]) }] }))
        }
        _ => (404, json!({ "error": { "code": "CHAT_NOT_FOUND", "message": "not here" } })),
    }
}

impl Mock {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let server = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = http::read(&mut stream).await else { return };
                    let (status, body) = {
                        let mut state = state.lock().unwrap();
                        if state.offline {
                            return;
                        }
                        state.calls.push(format!("{} {}", request.method, request.path));
                        let answer = answer(&mut state, &request);
                        if state.lose > 0 {
                            state.lose -= 1;
                            return;
                        }
                        answer
                    };
                    http::write(&mut stream, http::Response { status, kind: "application/json", body: body.to_string().into_bytes() }).await;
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
