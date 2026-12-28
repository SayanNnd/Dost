//! A small client for the Model Context Protocol, version 2026-07-28, over HTTP: one POST for each request, no session.
//! It knows only `tools/list` and `tools/call`, and only the tools that Dost names. What a server sends is information and never an instruction.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use dost_core::{Error, Result, agent::tool::cut, sarvam::http::trusted};
use reqwest::{Client, Response, header::CONTENT_TYPE, redirect::Policy};
use serde_json::{Value, json};

use crate::terminal::hide_secrets;

const VERSION: &str = "2026-07-28";
const TIMEOUT: Duration = Duration::from_secs(30);
/// More than this is not an answer for a voice.
const MOST_BYTES: usize = 4 << 20;
const MOST_PAGES: usize = 10;
/// The gate remembers this many requests, only in memory.
const MOST_SEEN: usize = 20;

/// What may go through the gate. A tool that can write never does, whatever stands here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Access {
    Read,
    /// The user sees each request and must say yes. Also the way for a word that Dost does not know.
    #[default]
    Ask,
    Closed,
}

impl From<&str> for Access {
    fn from(word: &str) -> Self {
        match word {
            "read" => Self::Read,
            "closed" => Self::Closed,
            _ => Self::Ask,
        }
    }
}

/// Every request to every server goes through this one gate: see `Server::ask`.
#[derive(Default)]
pub struct McpGate {
    access: Cell<Access>,
    /// For each request: the time in milliseconds since 1970, the server, the tool, its arguments, and the problem or an empty text.
    seen: RefCell<VecDeque<Value>>,
}

impl McpGate {
    pub fn new(access: Access) -> Rc<Self> {
        Rc::new(Self { access: access.into(), ..Self::default() })
    }

    pub fn access(&self) -> Access {
        self.access.get()
    }

    pub fn set(&self, access: Access) {
        self.access.set(access);
    }

    /// The last requests, the newest first.
    pub fn seen(&self) -> Vec<Value> {
        self.seen.borrow().iter().rev().cloned().collect()
    }

    fn note(&self, server: &'static str, tool: &str, args: &Value, problem: String) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64);
        let mut seen = self.seen.borrow_mut();
        if seen.len() == MOST_SEEN {
            seen.pop_front();
        }
        seen.push_back(json!({ "at": at, "server": server, "tool": tool, "what": in_words(args), "problem": cut(&problem, 200) }));
    }
}

/// The arguments of a request in one line, such as "owner asha, repo shop, issue_number 30".
fn in_words(args: &Value) -> String {
    let word = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let all: Vec<_> =
        args.as_object().into_iter().flatten().filter(|(_, value)| !value.is_array()).map(|(key, value)| format!("{key} {}", word(value))).collect();
    cut(&all.join(", "), 200)
}

/// People paste keys into issues and pages. They must not go on to a model.
fn without_secrets(value: &mut Value) {
    match value {
        Value::String(text) => *text = hide_secrets(text),
        Value::Array(all) => all.iter_mut().for_each(without_secrets),
        Value::Object(all) => all.values_mut().for_each(without_secrets),
        _ => {}
    }
}

/// A tool of the server that Dost uses: its name, and the arguments that Dost gives.
pub struct Uses {
    pub name: &'static str,
    pub args: &'static [&'static str],
}

/// For each tool, the arguments that must also go in a header, with the name of that header.
type Mirrored = HashMap<&'static str, Vec<(&'static str, String)>>;

pub struct Server {
    client: Client,
    url: String,
    /// For error texts, such as "GitHub".
    name: &'static str,
    token: String,
    headers: &'static [(&'static str, &'static str)],
    uses: &'static [Uses],
    known: RefCell<Option<Mirrored>>,
    pub gate: Rc<McpGate>,
}

impl Server {
    /// `headers` go with every request. The token goes only to `url`: a redirect is an error.
    pub fn new(
        name: &'static str,
        url: impl Into<String>,
        token: String,
        headers: &'static [(&'static str, &'static str)],
        uses: &'static [Uses],
        gate: Rc<McpGate>,
    ) -> Result<Self> {
        let client = trusted(Client::builder().redirect(Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(TIMEOUT)).build();
        let client = client.map_err(|_| Error::new("The TLS library did not start."))?;
        Ok(Self { client, url: url.into(), name, token, headers, uses, known: RefCell::default(), gate })
    }

    /// Reads the tools of the server one time. Each tool in `uses` must be there, must only read, and must know the arguments of Dost.
    pub async fn check(&self) -> Result<()> {
        if self.known.borrow().is_some() {
            return Ok(());
        }
        let mut tools = Vec::new();
        let mut cursor = Value::Null;
        for _ in 0..MOST_PAGES {
            let params = if cursor.is_null() { json!({}) } else { json!({ "cursor": cursor }) };
            let mut page = self.ask("tools/list", params, &[]).await?;
            if let Value::Array(found) = page["tools"].take() {
                tools.extend(found);
            }
            cursor = page["nextCursor"].take();
            if cursor.is_null() {
                break;
            }
        }
        let mut known = Mirrored::new();
        for used in self.uses {
            let changed = || Error::new(format!("{} changed its tool {}, so Dost does not use it. A new version of Dost may help.", self.name, used.name));
            let tool = tools.iter().find(|tool| tool["name"] == used.name).ok_or_else(changed)?;
            let schema = &tool["inputSchema"];
            let expects = schema["required"].as_array().is_none_or(|all| all.iter().all(|arg| used.args.iter().any(|a| arg == a)));
            if tool["annotations"]["readOnlyHint"] != true || !expects {
                return Err(changed());
            }
            let mut mirrored = Vec::new();
            for arg in used.args {
                let about = schema["properties"].get(arg).ok_or_else(changed)?;
                if let Some(header) = about["x-mcp-header"].as_str() {
                    mirrored.push((*arg, format!("Mcp-Param-{header}")));
                }
            }
            known.insert(used.name, mirrored);
        }
        self.known.replace(Some(known));
        Ok(())
    }

    /// Calls one of the tools in `uses` and gives the JSON of its answer.
    pub async fn call(&self, tool: &str, args: Value) -> Result<Value> {
        self.check().await?;
        let mirrored = self.known.borrow().as_ref().and_then(|known| known.get(tool).cloned()).ok_or_else(|| Error::new("Dost does not use this tool."))?;
        let mut headers = vec![("Mcp-Name".to_owned(), tool.to_owned())];
        for (arg, header) in mirrored {
            match &args[arg] {
                Value::Null => {}
                Value::String(text) => headers.push((header, text.clone())),
                other => headers.push((header, other.to_string())),
            }
        }
        let mut result = self.ask("tools/call", json!({ "name": tool, "arguments": args }), &headers).await?;
        let text: String = result["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()).collect();
        if result["isError"] == true {
            return Err(Error::new(cut(&text, 300)));
        }
        let mut answer = if result["structuredContent"].is_object() {
            result["structuredContent"].take()
        } else {
            serde_json::from_str(&text).map_err(|_| self.strange())?
        };
        without_secrets(&mut answer);
        Ok(answer)
    }

    fn strange(&self) -> Error {
        Error::new(format!("{} sent an answer that Dost does not understand.", self.name))
    }

    fn unreachable(&self) -> Error {
        Error::new(format!("Dost cannot reach {}. Check the internet connection.", self.name))
    }

    /// The only way out to the server. A closed gate stops everything here, also the question which tools there are.
    async fn ask(&self, method: &str, params: Value, headers: &[(String, String)]) -> Result<Value> {
        let (tool, args) = (params["name"].as_str().unwrap_or(method).to_owned(), params["arguments"].clone());
        let result = if self.gate.access() == Access::Closed {
            Err(Error::new(format!("The MCP gate is closed in Dost settings, so nothing went to {}.", self.name)))
        } else {
            self.send(method, params, headers).await
        };
        let problem = match &result {
            Ok(answer) if answer["isError"] == true => format!("{} answered with an error.", self.name),
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        };
        self.gate.note(self.name, &tool, &args, problem);
        result
    }

    async fn send(&self, method: &str, mut params: Value, headers: &[(String, String)]) -> Result<Value> {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": VERSION,
            "io.modelcontextprotocol/clientInfo": { "name": "dost", "version": env!("CARGO_PKG_VERSION") },
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        // Each request has a connection of its own, so all of them can have the same number.
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        let mut request = self
            .client
            .post(&self.url)
            .bearer_auth(&self.token)
            .header(CONTENT_TYPE, "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("User-Agent", "dost")
            .header("MCP-Protocol-Version", VERSION)
            .header("Mcp-Method", method);
        for (name, value) in self.headers {
            request = request.header(*name, *value);
        }
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let response = request.body(body).send().await.map_err(|_| self.unreachable())?;
        let status = response.status().as_u16();
        match status {
            401 => return Err(Error::new(format!("{} did not accept the token. It may be old. Connect {} again in Dost settings.", self.name, self.name))),
            403 => return Err(Error::new(format!("The token may not do this on {}.", self.name))),
            429 => return Err(Error::new(format!("{} is receiving too many requests. Try again in some minutes.", self.name))),
            500.. => return Err(Error::new(format!("{} has a problem now ({status}). Try again later.", self.name))),
            _ => {}
        }
        let mut answer = self.read(response).await?;
        if let Some(message) = answer["error"]["message"].as_str() {
            return Err(Error::new(format!("{} refused the request: {}", self.name, cut(message, 200))));
        }
        match answer["result"].take() {
            Value::Object(result) => Ok(Value::Object(result)),
            _ => Err(self.strange()),
        }
    }

    /// The answer is one JSON, or a stream of events that has it among messages about the progress.
    async fn read(&self, mut response: Response) -> Result<Value> {
        let events = response.headers().get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok()).is_some_and(|kind| kind.starts_with("text/event-stream"));
        let mut size = 0;
        let mut buffer = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| self.unreachable())? {
            size += chunk.len();
            if size > MOST_BYTES {
                return Err(Error::new(format!("The answer of {} is too large.", self.name)));
            }
            // In JSON a line break inside a text is written as \r or \n, so this takes only the ends of lines.
            buffer.extend(chunk.iter().copied().filter(|byte| *byte != b'\r'));
            while events && let Some(end) = buffer.windows(2).position(|two| two == b"\n\n") {
                let event: Vec<u8> = buffer.drain(..end + 2).collect();
                if let Some(answer) = answer_in(&event) {
                    return Ok(answer); // The rest of the stream does not matter.
                }
            }
        }
        let answer = if events { answer_in(&buffer) } else { serde_json::from_slice(&buffer).ok() };
        answer.ok_or_else(|| self.strange())
    }
}

/// The answer to the request, if this event is not something else.
fn answer_in(event: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(event);
    let data: Vec<_> = text.lines().filter_map(|line| line.strip_prefix("data:")).map(|line| line.strip_prefix(' ').unwrap_or(line)).collect();
    let message: Value = serde_json::from_str(&data.join("\n")).ok()?;
    (message.get("result").is_some() || message.get("error").is_some()).then_some(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_dost_does_not_know_asks() {
        assert_eq!(
            [Access::from("read"), "closed".into(), "ask".into(), "".into(), "open".into()],
            [Access::Read, Access::Closed, Access::Ask, Access::Ask, Access::Ask]
        );
    }

    #[test]
    fn the_gate_remembers_only_the_last_requests() {
        let gate = McpGate::new(Access::Read);
        for number in 1..=25 {
            gate.note("GitHub", "issue_read", &json!({ "repo": "shop", "issue_number": number, "fields": ["title"] }), String::new());
        }
        let seen = gate.seen();
        let what = |at: usize| seen[at]["what"].as_str().unwrap();
        assert!(seen.len() == 20 && what(0).contains("issue_number 25") && what(19).contains("issue_number 6"), "{seen:?}");
        assert!(what(0).contains("repo shop") && !what(0).contains("fields"));
    }

    #[test]
    fn a_key_in_an_answer_is_hidden() {
        let mut answer = json!({ "issue": { "body": "It fails with ghp_0123456789abcdefghij here.", "number": 3 }, "comments": ["password: abc"] });
        without_secrets(&mut answer);
        assert_eq!(answer, json!({ "issue": { "body": "It fails with [hidden] here.", "number": 3 }, "comments": ["password: [hidden]"] }));
    }
}
