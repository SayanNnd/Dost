//! An imitation of LinkedIn's interface for posts. It keeps what arrived, and it can lose an answer, refuse a file or belong to another person.
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use tokio::{io::BufReader, net::TcpListener, task::AbortHandle};

use crate::{http, sleep};

pub const TOKEN: &str = "AQTestTokenOfAshaThatIsLongEnoughForTheCheck0123456789";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Answer {
    #[default]
    Good,
    /// The post is public, and the connection ends without an answer.
    LostAfterPost,
    /// Nothing is public, and the connection ends without an answer.
    LostBeforePost,
    /// The post is public, and the answer does not say its number.
    WithoutNumber,
    /// An error of the server in the middle. Nothing is public.
    ServerError,
    /// This status, and nothing is public.
    Refused(u16),
}

pub struct State {
    /// Whose token it is.
    pub member: (String, String),
    pub answer: Answer,
    /// May this token read the posts of the member? LinkedIn gives that only to some programs.
    pub may_look: bool,
    /// The upload of a file fails.
    pub refuse_file: bool,
    /// How long an upload takes, in milliseconds.
    pub slow_file: u64,
    /// How often a file is still "PROCESSING".
    pub processing: u32,
    /// What is public, the newest last.
    pub posts: Vec<Value>,
    /// All requests, such as "POST /rest/posts".
    pub calls: Vec<String>,
    /// The bytes of the files that arrived.
    pub files: Vec<Vec<u8>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            member: ("asha1".into(), "Asha Rao".into()),
            answer: Answer::Good,
            may_look: false,
            refuse_file: false,
            slow_file: 0,
            processing: 0,
            posts: Vec::new(),
            calls: Vec::new(),
            files: Vec::new(),
        }
    }
}

pub struct Mock {
    pub url: String,
    state: Arc<Mutex<State>>,
    server: AbortHandle,
}

struct Reply {
    status: u16,
    headers: String,
    body: Value,
}

fn reply(status: u16, body: Value) -> Option<Reply> {
    Some(Reply { status, headers: String::new(), body })
}

/// None: the connection ends without an answer.
fn answer(state: &mut State, base: &str, request: &http::Request) -> Option<Reply> {
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let head = |name: &str| request.headers.get(name).map(String::as_str).unwrap_or_default();
    let has_token = head("authorization") == format!("Bearer {TOKEN}");
    let path = request.path.as_str();
    if path.starts_with("/file/") {
        // A picture needs the token. A part of a video must not have it.
        if state.refuse_file || has_token == path.contains("video") {
            return reply(403, json!({}));
        }
        state.files.push(request.body.clone());
        return Some(Reply { status: 201, headers: format!("etag: \"part-{}\"\r\n", state.files.len()), body: json!({}) });
    }
    if !has_token {
        return reply(401, json!({ "message": "Invalid access token", "status": 401 }));
    }
    let author = format!("urn:li:person:{}", state.member.0);
    match (request.method.as_str(), path) {
        ("GET", "/v2/userinfo") => return reply(200, json!({ "sub": state.member.0, "name": state.member.1 })),
        _ if head("linkedin-version").len() != 6 || head("x-restli-protocol-version") != "2.0.0" => return reply(400, json!({ "message": "VERSION_MISSING" })),
        _ => {}
    }
    match (request.method.as_str(), path) {
        ("POST", "/rest/images") if body["initializeUploadRequest"]["owner"] == author.as_str() => {
            reply(200, json!({ "value": { "uploadUrl": format!("{base}/file/image"), "image": "urn:li:image:C1" } }))
        }
        ("POST", "/rest/videos") if body["initializeUploadRequest"]["owner"] == author.as_str() => {
            let size = body["initializeUploadRequest"]["fileSizeBytes"].as_u64().unwrap();
            let parts = (0..size.div_ceil(4_194_304))
                .map(|n| json!({ "uploadUrl": format!("{base}/file/video{n}"), "firstByte": n * 4_194_304, "lastByte": ((n + 1) * 4_194_304).min(size) - 1 }));
            reply(200, json!({ "value": { "video": "urn:li:video:V1", "uploadToken": "", "uploadInstructions": parts.collect::<Vec<_>>() } }))
        }
        // The same path: the imitation tells the two by the body.
        ("POST", "/rest/videos") => {
            let want: Vec<_> = (1..=state.files.len()).map(|n| format!("part-{n}")).collect();
            if body["finalizeUploadRequest"]["uploadedPartIds"] == json!(want) {
                reply(200, json!({}))
            } else {
                reply(400, json!({ "message": "wrong parts" }))
            }
        }
        ("GET", path) if path.starts_with("/rest/images/") || path.starts_with("/rest/videos/") => {
            let status = if state.processing > 0 { "PROCESSING" } else { "AVAILABLE" };
            state.processing = state.processing.saturating_sub(1);
            reply(200, json!({ "status": status }))
        }
        ("GET", "/rest/posts") if state.may_look && head("x-restli-method") == "FINDER" => {
            reply(200, json!({ "elements": state.posts.iter().rev().collect::<Vec<_>>() }))
        }
        ("GET", "/rest/posts") => reply(403, json!({ "message": "Not enough permissions" })),
        ("POST", "/rest/posts") if body["author"] == author.as_str() => {
            let number = format!("urn:li:share:{}", 7000 + state.posts.len());
            let publish = |state: &mut State| {
                let mut post = body.clone();
                post["id"] = number.as_str().into();
                post["createdAt"] = json!(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64);
                state.posts.push(post);
            };
            match state.answer {
                Answer::Good => {
                    publish(state);
                    Some(Reply { status: 201, headers: format!("x-restli-id: {number}\r\n"), body: json!({}) })
                }
                Answer::WithoutNumber => {
                    publish(state);
                    reply(201, json!({}))
                }
                Answer::LostAfterPost => {
                    publish(state);
                    None
                }
                Answer::LostBeforePost => None,
                Answer::ServerError => reply(500, json!({ "message": "Internal Server Error" })),
                Answer::Refused(status) => reply(status, json!({ "message": "Not now", "status": status })),
            }
        }
        _ => reply(403, json!({ "message": "Wrong owner or address" })),
    }
}

impl Mock {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let (shared, base) = (state.clone(), url.clone());
        let server = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (state, base) = (shared.clone(), base.clone());
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = http::read(&mut stream).await else { return };
                    let wait = {
                        let mut state = state.lock().unwrap();
                        state.calls.push(format!("{} {}", request.method, request.path));
                        if request.path.starts_with("/file/") { state.slow_file } else { 0 }
                    };
                    sleep(wait).await;
                    let answer = answer(&mut state.lock().unwrap(), &base, &request);
                    let Some(Reply { status, headers, body }) = answer else { return };
                    http::write_with(&mut stream, http::Response { status, kind: "application/json", body: body.to_string().into_bytes() }, &headers).await;
                });
            }
        });
        Self { url, state, server: server.abort_handle() }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// How often a post was sent, with or without success.
    pub fn attempts(&self) -> usize {
        self.state().calls.iter().filter(|call| *call == "POST /rest/posts").count()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.server.abort();
    }
}
