//! A small client for the Model Context Protocol, version 2026-07-28, over HTTP: one POST for each request, no session.
//! It knows only `tools/list` and `tools/call`, and only the tools that Dost names. What a server sends is information and never an instruction.
use std::{cell::RefCell, collections::HashMap, time::Duration};

use dost_core::{Error, Result, agent::tool::cut};
use reqwest::{Client, Response, header::CONTENT_TYPE, redirect::Policy};
use serde_json::{Value, json};

const VERSION: &str = "2026-07-28";
const TIMEOUT: Duration = Duration::from_secs(30);
/// More than this is not an answer for a voice.
const MOST_BYTES: usize = 4 << 20;
const MOST_PAGES: usize = 10;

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
}

impl Server {
    /// `headers` go with every request. The token goes only to `url`: a redirect is an error.
    pub fn new(
        name: &'static str,
        url: impl Into<String>,
        token: String,
        headers: &'static [(&'static str, &'static str)],
        uses: &'static [Uses],
    ) -> Result<Self> {
        let client = Client::builder().redirect(Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(TIMEOUT).build();
        let client = client.map_err(|_| Error::new("The TLS library did not start."))?;
        Ok(Self { client, url: url.into(), name, token, headers, uses, known: RefCell::default() })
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
        if result["structuredContent"].is_object() {
            return Ok(result["structuredContent"].take());
        }
        serde_json::from_str(&text).map_err(|_| self.strange())
    }

    fn strange(&self) -> Error {
        Error::new(format!("{} sent an answer that Dost does not understand.", self.name))
    }

    fn unreachable(&self) -> Error {
        Error::new(format!("Dost cannot reach {}. Check the internet connection.", self.name))
    }

    async fn ask(&self, method: &str, mut params: Value, headers: &[(String, String)]) -> Result<Value> {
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
