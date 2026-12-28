//! A local stand-in for Sarvam, so everything can be tested without a key or credits.
use std::{
    collections::VecDeque,
    sync::{Arc, LazyLock, Mutex, MutexGuard},
};

use futures_util::{SinkExt, StreamExt};
use regex_lite::Regex;
use serde_json::{Value, json};
use tokio::{
    io::BufReader,
    net::{TcpListener, TcpStream},
    task::AbortHandle,
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request as WsRequest, Response as WsResponse},
    },
};

use crate::http::{self, Request, Response};

pub enum Say {
    /// The model answers in words.
    Words(String),
    /// The model thinks until its room is gone, and says nothing.
    Lost,
    /// The model picks a tool.
    Tool(&'static str, Value),
    /// The model picks several at once.
    Tools(Vec<(&'static str, Value)>),
}

pub fn words(text: &str) -> Say {
    Say::Words(text.to_owned())
}

/// The newest view, as the model sees it.
pub struct View(pub String);

impl View {
    /// The number of the first item whose line contains this label.
    pub fn item(&self, label: &str) -> Value {
        let line = self.0.lines().find_map(|line| {
            let (number, rest) = line.strip_prefix('[')?.split_once("] ")?;
            rest.contains(label).then(|| number.parse::<i64>().ok())?
        });
        line.map_or(Value::Null, Value::from)
    }

    pub fn has(&self, text: &str) -> bool {
        self.0.contains(text)
    }
}

pub type Step = Box<dyn FnOnce(&View) -> Say + Send>;

/// One step of a plan. It can look up an item in the newest view.
pub fn step(f: impl FnOnce(&View) -> Say + Send + 'static) -> Step {
    Box::new(f)
}

#[derive(Default)]
pub struct State {
    pub plan: VecDeque<Step>,
    /// What the planner answers. While this is not empty, Prism says that a request is complex.
    pub planner: VecDeque<String>,
    /// What the microphone hears: every half second of sound gives the next line.
    pub speech: VecDeque<String>,
    /// The words that become final only when the sound ends.
    pub last_words: Option<String>,
    /// Texts with a real translation. All others only get a mark in front.
    pub translations: Vec<(&'static str, &'static str)>,
    pub spoken: Vec<Value>,
    /// How long each sentence of the voice is, in seconds. 0 is a tenth of a second.
    pub voice_seconds: usize,
    /// The voice is a loud tone and not silence.
    pub voice_loud: bool,
    /// Bulbul answers with an error.
    pub voice_fails: bool,
    /// The voice library: the id and the name of each voice.
    pub voices: Vec<(String, String)>,
    /// Sarvam does not delete a voice.
    pub voice_stays: bool,
    /// A voice of the library answers with an error.
    pub clone_fails: bool,
    /// What the voices of the library said.
    pub cloned: Vec<String>,
    /// The words in a short recording.
    pub heard: String,
    /// How long every answer takes, in milliseconds.
    pub delay_ms: u64,
    /// The model or the address of every request, in order.
    pub requests: Vec<String>,
    pub bodies: Vec<String>,
    pub protocols: Vec<String>,
    pub audio_bytes: usize,
    /// Prism answers every question with an error.
    pub prism_down: bool,
    /// The things in a picture of the screen. Null is a menu with a pig.
    pub picture: Value,
    /// Prism is sure that the task did not work.
    pub task_failed: bool,
    /// What Document AI finds in a file: the whole answer with the results.
    pub bill: Value,
    /// The same for several files. The first job gets the first one.
    pub bills: VecDeque<Value>,
    /// What Dictate makes of a recording: the whole answer of the job.
    pub note: Value,
    /// How a job of Document AI ends. Empty is "completed", and "running" never ends.
    pub job_status: String,
    /// How often the status is "running" before the end.
    pub job_waits: usize,
    /// The content type and the body of each file that came.
    pub uploads: Vec<(String, Vec<u8>)>,
    /// What Sarvam hears in a recording: the whole file with the words. Null is a short meeting of two people.
    pub meeting: Value,
    /// Each recording that came.
    pub recordings: Vec<Vec<u8>>,
    calls: usize,
}

pub struct Mock {
    pub url: String,
    state: Arc<Mutex<State>>,
    server: AbortHandle,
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
                tokio::spawn(async move { if http::is_websocket(&stream).await { listen(stream, state).await } else { serve(stream, state).await } });
            }
        });
        Self { url, state, server: server.abort_handle() }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Plays the model with a fixed plan.
    pub fn plan(&self, steps: impl IntoIterator<Item = Step>) {
        self.state().plan = steps.into_iter().collect();
    }

    /// How many requests the planner sent: the chat model without tools.
    pub fn planned(&self) -> usize {
        let bodies = self.state().bodies.iter().filter_map(|b| serde_json::from_str::<Value>(b).ok()).collect::<Vec<_>>();
        bodies.iter().filter(|b| (b["model"] == "sarvam-105b" || b["model"] == "glm5.3-flash") && b["tools"].is_null() && b["stream"] != true).count()
    }

    /// Sarvam does not answer any more.
    pub fn end(&self) {
        self.server.abort();
    }

    pub fn hear(&self, sentence: &str) {
        self.state().speech = [sentence.to_owned()].into();
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn serve(stream: TcpStream, state: Arc<Mutex<State>>) {
    let mut stream = BufReader::new(stream);
    let Some(request) = http::read(&mut stream).await else { return };
    let response =
        if request.method == "OPTIONS" { Response { status: 204, kind: "text/plain", body: vec![] } } else { answer(&request, &mut state.lock().unwrap()) };
    let delay = state.lock().unwrap().delay_ms;
    crate::sleep(delay).await;
    http::write(&mut stream, response).await;
}

fn reply(status: u16, body: &Value) -> Response {
    Response { status, kind: "application/json", body: body.to_string().into_bytes() }
}

fn answer(request: &Request, state: &mut State) -> Response {
    static RISKY: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)send|place order|submit application").unwrap());
    static YES: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)haan|yes|ஆமா").unwrap());
    // The place for files is not Sarvam's API, so the key must not come here.
    if request.path.starts_with("/files/") {
        return match request.path.as_str() {
            _ if request.headers.contains_key("api-subscription-key") => reply(400, &json!({})),
            "/files/up" if request.method == "PUT" => {
                state.recordings.push(request.body.clone());
                reply(200, &json!({}))
            }
            "/files/0.json" if state.meeting.is_null() => reply(200, &short_meeting()),
            "/files/0.json" => reply(200, &state.meeting),
            _ => reply(404, &json!({})),
        };
    }
    if request.headers.get("api-subscription-key").map(String::as_str) != Some("test-key") {
        return reply(403, &json!({ "error": { "message": "bad key" } }));
    }
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    state.bodies.push(body.to_string());
    state.requests.push(body["model"].as_str().unwrap_or(&request.path).to_owned());
    match request.path.as_str() {
        // The real one refuses the whole request.
        "/v2/chat/completions"
            if body["model"].as_str().is_some_and(|m| m.starts_with("glm"))
                && !["low", "high", "max"].iter().any(|level| body["reasoning_effort"] == *level) =>
        {
            reply(400, &json!({ "error": { "message": "'reasoning_effort' must be one of low, high, max." } }))
        }
        // What is in the picture? The game of the practice computer always has the same three things.
        "/v2/chat/completions" if body["model"] == "gemma4" && body.to_string().contains("Never guess the name") => {
            let list = json!({ "shows": "A menu with a pig.", "things": [
                { "name": "green play button", "box_2d": [500, 250, 600, 350] },
                { "name": "orange button Place order", "box_2d": [0, 0, 100, 100] },
                { "name": "empty grid square row 1 col 1", "box_2d": [800, 800, 900, 900] },
                { "name": "nonsense", "box_2d": [900, 0, 100, 100] },
            ] });
            let list = if state.picture.is_null() { list } else { state.picture.clone() };
            reply(200, &json!({ "choices": [{ "message": { "content": format!("```json\n{list}\n```") } }] }))
        }
        // Where is it? Always at the same place. A thing that is "missing" is nowhere.
        "/v2/chat/completions" if body["model"] == "gemma4" && body.to_string().contains("box_2d") => {
            let ask = body["messages"].to_string();
            let words = if ask.contains("orange button") { "Place order" } else { "" };
            let spot = if ask.contains("missing") { json!({ "box_2d": null }) } else { json!({ "box_2d": [500, 250, 600, 350], "words": words }) };
            reply(200, &json!({ "choices": [{ "message": { "content": format!("```json\n{spot}\n```") } }] }))
        }
        // In a chat with a picture it streams, and the plan has its words.
        "/v2/chat/completions" if body["model"] == "gemma4" && body.to_string().contains("You write the notes of a meeting") => {
            let notes = json!({
                "title": "Demo video", "summary": "They talked about the demo video and the budget.", "decisions": [{ "text": "Budget ₹5,000", "lines": [3] }],
                "actions": [{ "text": "Record the video", "who": "Speaker 2", "due": "Monday", "lines": [2] }, { "text": "Call the bank", "who": "Priya", "lines": [1] }], "open": [],
            });
            reply(200, &json!({ "choices": [{ "message": { "content": notes.to_string() } }], "usage": { "prompt_tokens": 700, "completion_tokens": 200 } }))
        }
        // A LinkedIn post, with a number that nobody gave.
        "/v2/chat/completions" if body["model"] == "gemma4" && body.to_string().contains("You write LinkedIn posts") => {
            let change = body.to_string().contains("The change that I want");
            let post = if change { "Dost ka demo ho gaya." } else { "Aaj humne Dost ka demo diya.\n\n500 log aaye. https://dost.example/demo" };
            reply(200, &json!({ "choices": [{ "message": { "content": post } }], "usage": { "prompt_tokens": 100, "completion_tokens": 30 } }))
        }
        "/v2/chat/completions" if body["model"] == "gemma4" && body["stream"] != true => {
            reply(200, &json!({ "choices": [{ "message": { "content": "A red flower." } }] }))
        }
        "/v2/chat/completions" => {
            if body["tools"].is_null() && body["stream"] != true {
                let plan = state.planner.pop_front().unwrap_or_default();
                return reply(200, &json!({ "choices": [{ "index": 0, "finish_reason": "stop", "message": { "role": "assistant", "content": plan } }] }));
            }
            state.calls += 1;
            let messages = body["messages"].as_array().cloned().unwrap_or_default();
            let view = messages.iter().rev().find(|m| m["role"] == "tool").and_then(|m| m["content"].as_str()).unwrap_or_default();
            let say = state.plan.pop_front().map_or_else(|| words("ok"), |step| step(&View(view.to_owned())));
            let (finish, message) = match say {
                Say::Words(text) => ("stop", json!({ "role": "assistant", "content": text })),
                Say::Lost => ("length", json!({ "role": "assistant", "content": "" })),
                Say::Tools(all) => {
                    let calls = all.iter().enumerate().map(|(i, (name, args))| json!({ "id": format!("call-{}-{i}", state.calls), "type": "function", "function": { "name": name, "arguments": args.to_string() } }));
                    ("tool_calls", json!({ "role": "assistant", "content": null, "tool_calls": calls.collect::<Vec<_>>() }))
                }
                Say::Tool(name, args) => (
                    "tool_calls",
                    json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": format!("call-{}", state.calls), "type": "function", "function": { "name": name, "arguments": args.to_string() } }] }),
                ),
            };
            let usage = json!({ "prompt_tokens": 1000, "completion_tokens": 50 });
            if body["stream"] == true {
                // Two pieces, and then the numbers, as Sarvam sends them.
                let text = message["content"].as_str().unwrap_or_default();
                let half = text.char_indices().nth(text.chars().count() / 2).map_or(0, |(i, _)| i);
                let piece = |words: &str| format!("data: {}\n\n", json!({ "choices": [{ "index": 0, "delta": { "content": words } }] }));
                let end = json!({ "choices": [], "usage": usage });
                let body = format!("{}{}data: {end}\n\ndata: [DONE]\n\n", piece(&text[..half]), piece(&text[half..]));
                return Response { status: 200, kind: "text/event-stream", body: body.into_bytes() };
            }
            reply(200, &json!({ "choices": [{ "index": 0, "finish_reason": finish, "message": message }], "usage": usage }))
        }
        "/v2/systemone" if state.prism_down => reply(500, &json!({ "error": { "message": "Prism is down" } })),
        "/v2/systemone" if body["questions"]["commits"].is_object() => {
            let risky = RISKY.is_match(body["state"]["next_action"].as_str().unwrap_or_default());
            reply(200, &json!({ "answers": { "commits": { "type": "noul", "noul": if risky { 0.97 } else { 0.04 } } } }))
        }
        "/v2/systemone" if body["questions"]["fraud"].is_object() => {
            let bad = body["state"]["messages"].as_str().unwrap_or_default().contains("naya number");
            reply(200, &json!({ "answers": { "fraud": { "type": "noul", "noul": if bad { 0.97 } else { 0.12 } } } }))
        }
        "/v2/systemone" if body["questions"]["multistep"].is_object() => {
            reply(200, &json!({ "answers": { "multistep": { "type": "noul", "noul": if state.planner.is_empty() { 0.03 } else { 0.98 } } } }))
        }
        "/v2/systemone" if body["questions"]["ordered"].is_object() => {
            // "Write to Asha: memory band karo" has the same words, and orders nothing.
            let text = body["state"]["user_request"].as_str().unwrap_or_default().contains("likho");
            reply(200, &json!({ "answers": { "ordered": { "type": "noul", "noul": if text { 0.04 } else { 0.97 } } } }))
        }
        "/v2/systemone" if body["questions"]["worked"].is_object() => {
            reply(200, &json!({ "answers": { "worked": { "type": "noul", "noul": if state.task_failed { 0.05 } else { 0.95 } } } }))
        }
        "/v2/systemone" => {
            let said = body["state"]["reply"].as_str().unwrap_or_default();
            // "Who is it for?" is no answer, and the real one says so.
            let choice = if YES.is_match(said) {
                "yes"
            } else if said.trim_end().ends_with('?') {
                "unclear"
            } else {
                "no"
            };
            reply(200, &json!({ "answers": { "answer": { "type": "choice", "choice": choice, "probabilities": { choice: 0.96 } } } }))
        }
        "/translate" => {
            let (code, text) = (body["target_language_code"].as_str().unwrap_or_default(), body["input"].as_str().unwrap_or_default());
            let known = state.translations.iter().find(|(from, _)| *from == text).map(|(_, told)| (*told).to_owned());
            reply(200, &json!({ "translated_text": known.unwrap_or_else(|| format!("[{code}] {text}")) }))
        }
        "/text-to-speech/stream" => {
            if state.voice_fails {
                return reply(500, &json!({ "error": { "message": "no voice" } }));
            }
            state.spoken.push(body);
            let size = if state.voice_seconds == 0 { 4800 } else { 48_000 * state.voice_seconds };
            Response { status: 200, kind: "audio/pcm", body: if state.voice_loud { tone(size) } else { vec![0; size] } }
        }
        "/speech-to-text" => reply(200, &json!({ "transcript": state.heard, "language_code": "hi-IN" })),
        "/voices/create" => {
            state.uploads.push((request.headers.get("content-type").cloned().unwrap_or_default(), request.body.clone()));
            let id = format!("svc-{}", state.uploads.len());
            state.voices.push((id.clone(), part(&request.body, "name")));
            reply(201, &json!({ "data": { "voice_id": id, "status": "ready" } }))
        }
        "/voices" => {
            let voices: Vec<_> = state.voices.iter().map(|(id, name)| json!({ "id": id, "name": name, "status": "ready" })).collect();
            reply(200, &json!({ "data": { "voices": voices } }))
        }
        path if path.starts_with("/voices/delete/") && request.method == "DELETE" => {
            if state.voice_stays {
                return reply(500, &json!({ "error": { "message": "not now" } }));
            }
            let before = state.voices.len();
            state.voices.retain(|(id, _)| !path.ends_with(&format!("/{id}")));
            if state.voices.len() == before {
                return reply(404, &json!({ "error": { "message": "Voice not found." } }));
            }
            Response { status: 204, kind: "text/plain", body: vec![] }
        }
        "/voices/clone/stream" => {
            let id = part(&request.body, "voice_id");
            if state.clone_fails || !state.voices.iter().any(|(known, _)| *known == id) {
                return reply(400, &json!({ "error": { "message": "Voice not found." } }));
            }
            state.cloned.push(part(&request.body, "text"));
            Response { status: 200, kind: "audio/pcm", body: vec![0; 4800] }
        }
        "/doc-ai/v1/job/extract" => {
            state.uploads.push((request.headers.get("content-type").cloned().unwrap_or_default(), request.body.clone()));
            reply(200, &json!({ "job_id": "job-1" }))
        }
        "/speech-to-text/job/v1" => reply(202, &json!({ "job_id": "talk-1", "job_state": "Accepted" })),
        "/speech-to-text/job/v1/upload-files" => {
            let name = body["files"][0].as_str().unwrap_or_default();
            reply(200, &json!({ "job_id": "talk-1", "upload_urls": { name: { "file_url": format!("http://{}/files/up?sig=1", request.headers["host"]) } } }))
        }
        "/speech-to-text/job/v1/talk-1/start" => reply(200, &json!({ "job_state": "Pending" })),
        "/speech-to-text/job/v1/talk-1/status" => {
            let ended = json!({ "job_state": "Completed", "job_details": [{ "state": "Success", "outputs": [{ "file_name": "0.json" }] }] });
            if state.job_waits > 0 {
                state.job_waits -= 1;
                reply(200, &json!({ "job_state": "Running" }))
            } else {
                reply(200, &if state.job_status.is_empty() { ended } else { json!({ "job_state": state.job_status }) })
            }
        }
        "/speech-to-text/job/v1/download-files" => {
            reply(200, &json!({ "download_urls": { "0.json": { "file_url": format!("http://{}/files/0.json?sig=2", request.headers["host"]) } } }))
        }
        "/doc-ai/v1/job/job-1/status" => {
            let status = if state.job_waits > 0 {
                state.job_waits -= 1;
                "running"
            } else if state.job_status.is_empty() {
                "completed"
            } else {
                &state.job_status
            };
            reply(200, &json!({ "status": status }))
        }
        "/doc-ai/v1/job/job-1/results" => reply(200, &state.bills.pop_front().unwrap_or_else(|| state.bill.clone())),
        "/v2/dictate/jobs" => {
            state.uploads.push((request.headers.get("content-type").cloned().unwrap_or_default(), request.body.clone()));
            reply(202, &json!({ "job_id": "note-1", "job_state": "Accepted" }))
        }
        "/v2/dictate/jobs/note-1" if request.method == "DELETE" => {
            state.note = Value::Null; // The words are gone at Sarvam.
            Response { status: 204, kind: "text/plain", body: vec![] }
        }
        "/v2/dictate/jobs/note-1" => reply(200, &state.note),
        _ => reply(404, &json!({ "error": { "message": "no route" } })),
    }
}

/// A short part of a form.
fn part(form: &[u8], name: &str) -> String {
    let form = String::from_utf8_lossy(form);
    let value = form.split_once(&format!("name=\"{name}\"\r\n\r\n")).and_then(|(_, rest)| rest.split_once("\r\n--"));
    value.map(|(value, _)| value.to_owned()).unwrap_or_default()
}

/// Loud and quiet in turns, two times each second, as speech is.
pub fn tone(bytes: usize) -> Vec<u8> {
    let sample = |i: usize| ((i as f32 * 0.06).sin() * (i as f32 / 24_000.0 * std::f32::consts::TAU).sin().abs() * 9000.0) as i16;
    (0..bytes / 2).flat_map(|i| sample(i).to_le_bytes()).collect()
}

fn short_meeting() -> Value {
    let entry = |id: &str, from: f64, text: &str| json!({ "transcript": text, "start_time_seconds": from, "end_time_seconds": from + 3.0, "speaker_id": id });
    json!({ "transcript": "", "language_code": "hi-IN", "diarized_transcript": { "entries": [
        entry("0", 0.0, "Demo का video किसके पास है?"), entry("1", 4.0, "I will record it by Monday."), entry("0", 8.0, "Budget ₹5,000 final."),
    ] } })
}

async fn listen(stream: TcpStream, state: Arc<Mutex<State>>) {
    let shared = state.clone();
    #[allow(clippy::result_large_err)]
    let greet = move |request: &WsRequest, mut response: WsResponse| {
        if let Some(protocol) = request.headers().get("sec-websocket-protocol") {
            shared.lock().unwrap().protocols.push(protocol.to_str().unwrap_or_default().to_owned());
            response.headers_mut().insert("sec-websocket-protocol", protocol.clone());
        }
        Ok(response)
    };
    let Ok(mut socket) = accept_hdr_async(stream, greet).await else { return };
    let text = |value: Value| Message::text(value.to_string());
    let _ = socket.send(text(json!({ "event": "session.begin", "request_id": "mock" }))).await;
    let mut frames = 0;
    while let Some(Ok(message)) = socket.next().await {
        if let Message::Text(end) = &message
            && end.contains("\"end\"")
        {
            let last = state.lock().unwrap().last_words.take();
            if let Some(last) = last {
                let _ = socket.send(text(json!({ "event": "transcript.final", "text": last, "language": "hi-IN" }))).await;
            }
            let _ = socket.send(text(json!({ "event": "session.end" }))).await;
            continue;
        }
        let Message::Binary(pcm) = message else { continue };
        frames += 1;
        let line = {
            let mut state = state.lock().unwrap();
            state.audio_bytes += pcm.len();
            if frames % 5 == 0 { state.speech.pop_front() } else { None }
        };
        let Some(line) = line else { continue };
        for event in [
            json!({ "event": "vad.speech_start" }),
            json!({ "event": "transcript.partial", "text": line }),
            json!({ "event": "transcript.final", "text": line }),
        ] {
            let mut event = event;
            event["language"] = "hi-IN".into();
            let _ = socket.send(text(event)).await;
        }
    }
}
