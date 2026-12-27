//! Sarvam Managed Agents as a worker for a job in the background: the agent runs at Sarvam and searches with its own tools.
//! So the job goes on while this computer is off, and Dost asks for the result when it is back.
//!
//! - Sarvam gets the words of the job and nothing else. After the job, Dost deletes the agent and its conversation there.
//! - A question has a number of its own. When the answer gets lost, Dost sends the same number again, and Sarvam does the work one time.
//! - Dost does not believe the prices: it opens each source itself and looks.
use std::time::Duration;

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        research::{Read, rules, task},
        web::is_public,
    },
    jobs::{Link, Order, Pages, Report, Worker},
    rt::{clock, sleep, unique},
    settings::{SARVAM_105B, Settings},
    usage::{CHAT, Count},
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

/// The only address that gets the key for this.
pub const MANAGED: &str = "https://chat.sarvamclaw.sarvam.ai";
/// How long Sarvam or the internet can be away.
const OFFLINE_MS: f64 = 10.0 * 60_000.0;
const LONGEST_MS: f64 = 15.0 * 60_000.0;
/// How many sources Dost opens to look at their prices.
const LOOKS: usize = 10;

const HOW: &str = "\
- Use web search. Search at most 8 times, and choose the pages that show what you need: for a price the page of the shop, for a fact the page of the maker or of an office.\n\
- Never make a file, never write code and never promise a next step. Your first answer in words is the report, and nothing else: only JSON, without a block of code, in this form:\n\
{\"title\":\"\",\"summary\":\"\",\"rows\":[{\"name\":\"\",\"price\":\"\",\"source\":\"https://...\",\"facts\":[\"\"]}],\"parts\":[{\"title\":\"\",\"text\":\"\",\"sources\":[\"https://...\"]}],\"missing\":[\"\"],\
\"labels\":{\"price\":\"Price\",\"source\":\"Source\",\"sources\":\"Sources\",\"unproven\":\"Not verified\",\"missing\":\"Not found\"}}\n\
- \"rows\" is for a comparison: one row for each thing, with two to five short facts. \"parts\" is for everything else.";
const AGAIN: &str = "This is not the report. Answer now with the report from what you found: only JSON, in the form of your instructions.";

/// What Dost keeps to go on after a break.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Mark {
    agent: String,
    conversation: String,
    /// The number of the question. It is on the disk before the question goes out.
    message: String,
    response: String,
    /// The agent got its second and last question.
    second: bool,
    /// What the first question cost.
    spent: f64,
}

pub struct Managed {
    base: String,
    settings: Settings,
    read: Read,
    client: reqwest::Client,
    /// Between two looks at the work.
    pause: Duration,
}

fn problem(status: u16, body: &Value) -> Error {
    let code = body["error"]["code"].as_str().unwrap_or_default();
    Error::new(match status {
        401 | 403 => "Sarvam did not accept the API key for managed agents. Choose Dost itself as the worker in Settings.".into(),
        402 => "Sarvam says that there are no credits left.".into(),
        _ if code.contains("BALANCE") => "Sarvam says that there are no credits left.".into(),
        _ => {
            let why: String = body["error"]["message"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
            format!("Sarvam's agents answered with the error {status}. {why}").trim_end().to_owned()
        }
    })
}

/// The number of something that Sarvam made. It goes in an address, so only the signs that Sarvam uses.
fn number(body: &Value, key: &str) -> Result<String> {
    let found = body[key].as_str().filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)));
    found.map(str::to_owned).ok_or_else(|| Error::new("Sarvam's agents gave an answer that Dost does not understand."))
}

/// The list has no price for managed agents. This is what the same tokens cost with Sarvam 105B.
fn cost(usage: &Value) -> f64 {
    let tokens = |key: &str| usage[key].as_u64().unwrap_or_default();
    Count { requests: 1, input: tokens("inputTokens"), cached: tokens("cachedInputTokens"), output: tokens("outputTokens"), ..Count::default() }.rupees(CHAT)
}

impl Managed {
    /// `base` is `MANAGED`, or the imitation in a test.
    pub fn new(base: &str, settings: Settings, read: Read, pause: Duration) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .build()
            .expect("the TLS library starts");
        Self { base: base.into(), settings, read, client, pause }
    }

    async fn once(&self, method: Method, path: &str, body: Option<&Value>) -> Option<(u16, Value)> {
        let request = self.client.request(method, format!("{}{path}", self.base)).timeout(Duration::from_secs(40));
        let request = request.bearer_auth(&self.settings.api_key).header("X-Panja-Origin", "managed_agents");
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(body.to_string()),
            None => request,
        };
        let response = request.send().await.ok()?;
        let status = response.status().as_u16();
        // A connection that ends in the middle gives no answer.
        let bytes = response.bytes().await.ok()?;
        Some((status, serde_json::from_slice(&bytes).unwrap_or_default()))
    }

    /// It counts as gone when Sarvam does not know it any more.
    async fn take_away(&self, path: &str) -> bool {
        matches!(self.once(Method::DELETE, path, None).await, Some((200..=299 | 404 | 410, _)))
    }

    /// Asks until there is an answer. All that Dost asks twice is safe to ask twice.
    async fn call(&self, link: &dyn Link, method: Method, path: &str, body: Option<&Value>) -> Result<Value> {
        let (started, mut wait) = (clock(), self.pause);
        loop {
            match self.once(method.clone(), path, body).await {
                Some((200..=299, body)) => return Ok(body),
                Some((429 | 500..=599, _)) => link.step("Sarvam is busy. Dost tries again"),
                Some((409, body)) if body["error"]["code"].as_str().is_some_and(|code| code.contains("STARTING")) => {}
                Some((status, body)) => return Err(problem(status, &body)),
                None => link.step("Waiting for the internet"),
            }
            if clock() - started > OFFLINE_MS {
                return Err(Error::new("Sarvam's agents did not answer for 10 minutes."));
            }
            sleep(wait).await;
            wait = (wait * 2).min(self.pause * 10);
        }
    }

    /// An agent with only a web search: no programs, no files, no other agents, and an end to its tokens.
    async fn prepare(&self, order: &Order, link: &dyn Link, mark: &mut Mark) -> Result<()> {
        link.step("Starting an agent at Sarvam");
        let tokens = (order.most / 25.0 * 1e6).clamp(20_000.0, 120_000.0) as u64;
        let agent = json!({
            "name": format!("Dost {}", order.id),
            "instructions": rules(HOW),
            "settings": {
                "version": 1, "model": SARVAM_105B, "reasoning": "low", "max_output_tokens": 4000,
                "limits": { "max_turns": 14, "max_tool_calls_per_turn": 14, "max_tokens_per_turn": tokens },
                "builtin_tools": { "web_search": true, "clarify": false, "sandbox": false, "code_mode": false, "todo": false, "schedules": false, "subagents": false },
            },
        });
        let id = number(&self.call(link, Method::POST, "/v2/agents", Some(&agent)).await?, "id")?;
        mark.agent.clone_from(&id);
        link.keep(json!(mark))?;
        self.call(link, Method::POST, &format!("/v2/agents/{id}/versions"), Some(&json!({ "note": "1" }))).await?;
        self.call(link, Method::POST, &format!("/v2/agents/{id}/deploy"), Some(&json!({}))).await?;
        let conversation = json!({ "agentId": id, "title": "Dost" });
        mark.conversation = number(&self.call(link, Method::POST, "/v1/conversations", Some(&conversation)).await?, "id")?;
        mark.message = unique();
        link.keep(json!(mark))
    }

    /// Sends the question, or finds it again, and waits for the answer in words.
    async fn answer(&self, order: &Order, link: &dyn Link, mark: &mut Mark) -> Result<String> {
        if mark.response.is_empty() {
            let words = if mark.second { AGAIN.to_owned() } else { task(order) };
            let question = json!({
                "id": mark.conversation, "agentId": mark.agent, "stream": false,
                "message": { "id": mark.message, "role": "user", "parts": [{ "type": "text", "text": words }] },
            });
            mark.response = number(&self.call(link, Method::POST, "/v1/responses", Some(&question)).await?, "responseId")?;
            link.keep(json!(mark))?;
        }
        let place = format!("/v1/conversations/{}/responses/{}", mark.conversation, mark.response);
        let started = clock();
        loop {
            let now = self.call(link, Method::GET, &format!("{place}/status"), None).await?;
            let spent = mark.spent + cost(&now["usage"]);
            link.spent(spent);
            let status = now["status"].as_str().unwrap_or_default();
            if status == "completed" {
                mark.spent = spent;
                break;
            }
            if spent > order.most {
                return Err(Error::new(format!("The job reached its limit of ₹{:.0} before the report was ready.", order.most)));
            }
            match status {
                "in_progress" if clock() - started < LONGEST_MS => {}
                "in_progress" => return Err(Error::new("The job took longer than 15 minutes.")),
                "requires_action" => {
                    return Err(Error::new("The agent asked a question, and nobody can answer it in the background. Say more in the job and try again."));
                }
                "stopped" => return Err(Error::new("Sarvam stopped the agent before the report was ready.")),
                _ => return Err(Error::new("The agent at Sarvam failed. Try it again.")),
            }
            let searches = now["usage"]["webSearchRequests"].as_u64().unwrap_or_default();
            link.step(&if searches == 0 { "The agent at Sarvam works".into() } else { format!("The agent at Sarvam searched {searches} times") });
            sleep(self.pause).await;
        }
        let answer = self.call(link, Method::GET, &place, None).await?;
        let parts = answer["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|message| message["role"] != "user")
            .flat_map(|m| m["parts"].as_array().into_iter().flatten());
        Ok(parts.filter(|part| part["type"] == "text").filter_map(|part| part["text"].as_str()).next_back().unwrap_or_default().to_owned())
    }

    /// Opens the sources and decides about each price.
    async fn prove(&self, report: &mut Report, link: &dyn Link) {
        let mut sources: Vec<String> = Vec::new();
        for source in report.rows.iter().map(|row| &row.source).chain(report.parts.iter().flat_map(|part| &part.sources)) {
            if !sources.contains(source) {
                sources.push(source.clone());
            }
        }
        let mut pages = Pages::new();
        for url in sources.iter().filter_map(|source| Url::parse(source).ok()).filter(is_public).take(LOOKS) {
            link.step(&format!("Checking {}", url.host_str().unwrap_or_default().trim_start_matches("www.")));
            if let Ok(page) = (self.read)(url.clone()).await {
                pages.insert(url.to_string(), page["text"].as_str().unwrap_or_default().to_owned());
            }
        }
        report.prove(&pages);
    }

    async fn run(&self, order: &Order, link: &dyn Link, mark: &mut Mark) -> Result<Report> {
        self.settings.need(dost_core::settings::Model::Chat)?;
        if mark.conversation.is_empty() || mark.message.is_empty() {
            self.prepare(order, link, mark).await?;
        }
        let mut report = loop {
            let answer = self.answer(order, link, mark).await?;
            match Report::find(&answer) {
                Ok(report) if !report.rows.is_empty() || !report.parts.is_empty() => break report,
                _ if mark.second => return Err(Error::new("The agent at Sarvam gave no report. Say the job in other words and try again.")),
                _ => {}
            }
            (mark.second, mark.message, mark.response) = (true, unique(), String::new());
            link.keep(json!(mark))?;
        };
        self.prove(&mut report, link).await;
        Ok(report)
    }
}

impl Worker for Managed {
    fn work<'a>(&'a self, order: &'a Order, link: &'a dyn Link) -> LocalBoxFuture<'a, Result<Report>> {
        Box::pin(async move {
            let mut mark: Mark = serde_json::from_value(link.mark()).unwrap_or_default();
            self.run(order, link, &mut mark).await
        })
    }

    /// One try for each part. The list of the jobs asks again when something stays.
    fn leave(&self, mark: Value) -> LocalBoxFuture<'_, bool> {
        Box::pin(async move {
            let mark: Mark = serde_json::from_value(mark).unwrap_or_default();
            let mut gone = true;
            if !mark.conversation.is_empty() {
                self.once(Method::POST, &format!("/v1/conversations/{}/stop", mark.conversation), None).await;
                gone &= self.take_away(&format!("/v1/conversations/{}", mark.conversation)).await;
            }
            if !mark.agent.is_empty() {
                gone &= self.take_away(&format!("/v2/agents/{}", mark.agent)).await;
            }
            gone
        })
    }
}
