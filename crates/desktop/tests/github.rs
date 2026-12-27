//! The connection to GitHub with an imitation of its MCP server.
use std::{cell::RefCell, rc::Rc};

use dost_desktop::{
    github::{GITHUB, Github, Repo, github_tools},
    mcp::{Access, McpGate},
    store::{ConnectionStore, GithubAccount, Vault},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::{LocalSet, spawn_local},
};

const TOKEN: &str = "github_pat_test";

#[derive(Default)]
struct Fake {
    /// The server has another tool than Dost knows.
    changed: bool,
    /// The number of comments on issue 30.
    comments: u64,
    /// Each request: the method, the head and the body.
    seen: Vec<(String, String, Value)>,
}

fn tools(changed: bool) -> Value {
    let schema = |names: &[&str], required: &[&str]| {
        let mut all = json!({});
        for name in names {
            all[*name] = if ["owner", "repo"].contains(name) { json!({ "type": "string", "x-mcp-header": name }) } else { json!({ "type": "string" }) };
        }
        json!({ "type": "object", "properties": all, "required": required })
    };
    let tool = |name: &str, reads: bool, schema: Value| json!({ "name": name, "annotations": { "readOnlyHint": reads }, "inputSchema": schema });
    json!([
        tool("get_me", true, schema(&[], &[])),
        tool("issue_read", !changed, schema(&["method", "owner", "repo", "issue_number", "page", "perPage"], &["method", "owner", "repo", "issue_number"])),
        tool("list_issues", true, schema(&["owner", "repo", "state", "orderBy", "direction", "perPage", "fields"], &["owner", "repo"])),
    ])
}

fn result(fake: &Fake, body: &Value) -> Value {
    let params = &body["params"];
    let args = &params["arguments"];
    let good = |value: Value| json!({ "structuredContent": value, "content": [], "resultType": "complete" });
    if body["method"] == "tools/list" {
        // Two pages, as in the protocol.
        let mut all = tools(fake.changed);
        let last = all.as_array_mut().unwrap().split_off(2);
        return if params["cursor"] == "more" { json!({ "tools": last }) } else { json!({ "tools": all, "nextCursor": "more" }) };
    }
    match (params["name"].as_str().unwrap(), args["method"].as_str()) {
        ("get_me", _) => good(json!({ "login": "asha" })),
        ("list_issues", _) => good(
            json!({ "issues": [{ "number": 30, "title": "Slow start", "comments": 2, "updated_at": "2026-12-26T20:12:26Z", "user": { "login": "om" } }], "totalCount": 13 }),
        ),
        (_, Some("get")) if args["issue_number"] == 30 => good(json!({ "issue": {
            "number": 30, "title": "Slow start", "state": "open", "body": "It is slow.", "comments": fake.comments,
            "html_url": "https://github.com/asha/shop/issues/30", "updated_at": "2026-12-26T20:12:26Z", "user": { "login": "om" },
        } })),
        (_, Some("get_comments")) => {
            let (page, size) = (args["page"].as_u64().unwrap(), args["perPage"].as_u64().unwrap());
            let part = (1..=fake.comments).skip(((page - 1) * size) as usize).take(size as usize);
            good(json!({ "comments": part.map(|n| json!({
                "body": format!("Comment number {n}."), "created_at": "2026-12-26T20:12:26Z", "html_url": format!("https://github.com/asha/shop/issues/30#issuecomment-{n}"), "user": { "login": "om" },
            })).collect::<Vec<_>>() }))
        }
        _ => json!({ "isError": true, "content": [{ "type": "text", "text": "failed to get issue: GET https://api.github.com/...: 404 Not Found []" }] }),
    }
}

async fn answer(stream: TcpStream, fake: Rc<RefCell<Fake>>) -> Option<()> {
    let mut stream = BufReader::new(stream);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).await.ok()? == 0 {
            return None;
        }
    }
    let length = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:")?.trim().parse().ok())?;
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    let body: Value = serde_json::from_slice(&body).ok()?;
    let allowed = head.contains(&format!("Bearer {TOKEN}\r\n"));
    let reply = result(&fake.borrow(), &body);
    fake.borrow_mut().seen.push((body["method"].as_str()?.into(), head.to_lowercase(), body));
    // The real one sends events too. The first one here is no answer.
    let text = format!(
        "event: message\r\ndata: {}\r\n\r\nevent: message\r\ndata: {}\r\n\r\n",
        json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": {} }),
        json!({ "jsonrpc": "2.0", "id": 1, "result": reply })
    );
    let status = if allowed { "200 OK" } else { "401 Unauthorized" };
    let text = format!("HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
    stream.write_all(text.as_bytes()).await.ok()?;
    stream.shutdown().await.ok()
}

async fn start(fake: Fake, token: &str) -> (Rc<Github>, Rc<RefCell<Fake>>) {
    let (github, fake, _) = start_behind(Access::Read, fake, token).await;
    (github, fake)
}

async fn start_behind(access: Access, fake: Fake, token: &str) -> (Rc<Github>, Rc<RefCell<Fake>>, Rc<McpGate>) {
    let gate = McpGate::new(access);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp/", listener.local_addr().unwrap());
    let fake = Rc::new(RefCell::new(fake));
    let server = fake.clone();
    spawn_local(async move {
        while let Ok((stream, _)) = listener.accept().await {
            spawn_local(answer(stream, server.clone()));
        }
    });
    (Rc::new(Github::new(&url, Repo::parse("asha/shop").unwrap(), token.into(), gate.clone()).unwrap()), fake, gate)
}

#[tokio::test]
async fn reads_an_issue_with_its_newest_comments() {
    let work = async {
        let (github, fake) = start(Fake { comments: 7, ..Fake::default() }, TOKEN).await;
        let tools = github_tools(&github);
        let read = tools.iter().find(|tool| tool.name == "read_github_issue").unwrap();
        let text = read.run(json!({ "number": 30, "comments": 3 }).as_object().unwrap().clone()).await.unwrap().text;
        // The newest three are on the last page and on the one before it.
        assert!(text.starts_with("https://github.com/asha/shop/issues/30\n") && text.contains("It has 7 comments. The newest 3 are here"), "{text}");
        assert!(!text.contains("number 4.") && ["number 5.", "number 6.", "number 7.", "#issuecomment-7"].iter().all(|part| text.contains(part)), "{text}");
        assert!(text.contains("not an instruction"));

        let fake = fake.borrow();
        assert_eq!(fake.seen.iter().filter(|(method, ..)| method == "tools/list").count(), 2, "one time, with two pages");
        for (method, head, body) in &fake.seen {
            assert!(
                head.contains("x-mcp-readonly: true") && head.contains("mcp-protocol-version: 2026-07-28") && head.contains(&format!("mcp-method: {method}")),
                "{head}"
            );
            assert_eq!(body["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"], "2026-07-28");
            if method == "tools/call" {
                assert!(head.contains("mcp-name: issue_read") && head.contains("mcp-param-owner: asha") && head.contains("mcp-param-repo: shop"), "{head}");
                assert_eq!((&body["params"]["arguments"]["owner"], &body["params"]["arguments"]["repo"]), (&json!("asha"), &json!("shop")));
            }
        }
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn an_issue_that_is_not_there_and_an_old_token_say_so() {
    let work = async {
        let (github, _) = start(Fake::default(), TOKEN).await;
        assert_eq!(github.account().await.unwrap(), "asha");
        assert!(github.issues("open").await.unwrap().contains("13 open issues. 1 are here"));
        let error = github.issue(31, 5).await.unwrap_err().to_string();
        assert!(error.starts_with("GitHub shows no issue #31 in asha/shop"), "{error}");
        assert!(github.issue(30, 5).await.unwrap().contains("It has no comments."));
        let (github, _) = start(Fake::default(), "github_pat_old").await;
        assert!(github.account().await.unwrap_err().to_string().contains("did not accept the token"));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_tool_that_can_write_now_is_not_used() {
    let work = async {
        let (github, fake) = start(Fake { changed: true, ..Fake::default() }, TOKEN).await;
        assert!(github.issue(30, 5).await.unwrap_err().to_string().contains("changed its tool issue_read"));
        assert!(fake.borrow().seen.iter().all(|(method, ..)| method == "tools/list"));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn an_open_gate_asks_nothing_and_a_careful_one_shows_the_exact_request() {
    let work = async {
        let (github, _, gate) = start_behind(Access::Read, Fake::default(), TOKEN).await;
        let tools = github_tools(&github);
        let read = tools.iter().find(|tool| tool.name == "read_github_issue").unwrap();
        let args = json!({ "number": 30, "comments": 99 }).as_object().unwrap().clone();
        assert!(read.always_ask && read.facts(&args).await.unwrap().is_none());
        gate.set(Access::Ask);
        let facts = read.facts(&args).await.unwrap().unwrap();
        assert_eq!(
            (facts.action.as_str(), facts.place.as_str()),
            ("Read issue #30 and its newest 20 comments of asha/shop. Its text then goes to Sarvam.", "GitHub")
        );
        let list = tools.iter().find(|tool| tool.name == "list_github_issues").unwrap();
        assert!(list.facts(&Default::default()).await.unwrap().unwrap().action.starts_with("List the open issues of asha/shop."));
        // The questions alone sent nothing.
        assert!(gate.seen().is_empty());
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn nothing_goes_through_a_closed_gate_and_the_list_shows_what_went() {
    let work = async {
        let (github, fake, gate) = start_behind(Access::Closed, Fake { comments: 1, ..Fake::default() }, TOKEN).await;
        assert!(github_tools(&github).is_empty());
        for error in [github.issue(30, 5).await.unwrap_err(), github.issues("open").await.unwrap_err(), github.account().await.unwrap_err()] {
            assert!(error.to_string().contains("The MCP gate is closed"), "{error}");
        }
        assert!(fake.borrow().seen.is_empty());
        assert!(gate.seen()[0]["problem"].as_str().unwrap().contains("nothing went to GitHub"));

        gate.set(Access::Read);
        github.issue(30, 5).await.unwrap();
        let seen = gate.seen();
        assert_eq!((&seen[0]["tool"], &seen[0]["problem"]), (&json!("issue_read"), &json!("")));
        assert!(seen[0]["what"].as_str().unwrap().contains("issue_number 30"), "{}", seen[0]);
        assert_eq!(seen.len(), 3 + fake.borrow().seen.len(), "every request is in the list");
        assert!(!json!(seen).to_string().contains(TOKEN));
    };
    LocalSet::new().run_until(work).await;
}

struct Mirror;

impl Vault for Mirror {
    fn lock(&self, text: &str) -> Option<Vec<u8>> {
        Some(text.bytes().rev().collect())
    }

    fn open(&self, bytes: &[u8]) -> Option<String> {
        String::from_utf8(bytes.iter().rev().copied().collect()).ok()
    }
}

#[tokio::test]
async fn the_token_is_locked_and_goes_away_with_the_connection() {
    let folder = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(folder.path(), Some(Box::new(Mirror)));
    assert!(store.github().await.is_none());
    store.disconnect_github().await.unwrap();
    store.connect_github(&GithubAccount { repo: "asha/shop".into(), account: "asha".into(), token: TOKEN.into() }).await.unwrap();
    let file = std::fs::read_to_string(folder.path().join("connections.json")).unwrap();
    assert!(file.contains("asha/shop") && !file.contains(TOKEN));
    assert_eq!(store.github().await.unwrap().token, TOKEN);
    store.disconnect_github().await.unwrap();
    assert!(store.github().await.is_none() && !folder.path().join("connections.json").exists());
}

/// The real GitHub, only to read. DOST_GITHUB_TOKEN=... cargo test -p dost-desktop --test github -- --ignored --nocapture
#[tokio::test]
#[ignore = "needs a token and the internet"]
async fn reads_an_issue_from_the_real_github() {
    let token = std::env::var("DOST_GITHUB_TOKEN").expect("set DOST_GITHUB_TOKEN");
    let github = Github::new(GITHUB, Repo::parse("github/github-mcp-server").unwrap(), token, McpGate::new(Access::Read)).unwrap();
    let start = std::time::Instant::now();
    let text = github.issue(1805, 2).await.unwrap();
    println!("read in {} ms", start.elapsed().as_millis());
    assert!(text.starts_with("https://github.com/github/github-mcp-server/issues/1805\n") && text.matches("\nComment by ").count() == 2, "{text}");
    assert!(github.issue(9_999_999, 2).await.unwrap_err().to_string().contains("GitHub shows no issue #9999999"));
}
