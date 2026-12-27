//! LinkedIn's own interface for posts. The token belongs to the user and goes only to LinkedIn.
//! The most important thing here is what an answer proves: a post that went out without a clear answer is neither done nor failed.
use std::{cell::Cell, time::Duration};

use dost_core::{Error, Result, rt};
use reqwest::{Method, RequestBuilder, Response};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

/// The only address that ever gets the token.
pub const LINKEDIN: &str = "https://api.linkedin.com";
/// LinkedIn keeps each version for about a year.
const VERSION: &str = "202611";
/// LinkedIn wants a video in pieces of this size.
const PIECE: usize = 4_194_304;
/// How long LinkedIn can say nothing.
const PATIENCE: Duration = Duration::from_secs(40);
/// A long clip needs minutes on a slow line.
const UPLOAD: Duration = Duration::from_secs(15 * 60);
/// How often and how long Dost asks if a picture or a video is ready.
const LOOKS: u32 = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
}

impl Account {
    fn urn(&self) -> String {
        format!("urn:li:person:{}", self.id)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    #[default]
    Everyone,
    Connections,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Picture,
    Video,
}

/// The one file of a post. Its bytes are in the folder of Dost under `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// What the bytes add up to, so that a file that somebody changed never goes out.
    pub mark: String,
}

/// Everything that the user approves. A yes counts only for exactly this.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exact {
    pub account: Account,
    pub audience: Audience,
    pub text: String,
    pub media: Option<Media>,
}

/// What happened to a post that Dost sent.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// LinkedIn made it and gave this number.
    Posted(String),
    /// LinkedIn or the network refused it before anything was public.
    Refused(String),
    /// Nobody knows.
    Unsure(String),
}

/// The address of a post, from the number that LinkedIn gave.
pub fn link(urn: &str) -> Option<String> {
    let number = ["urn:li:share:", "urn:li:ugcPost:"].iter().find_map(|kind| urn.strip_prefix(kind))?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| format!("https://www.linkedin.com/feed/update/{urn}/"))
}

/// LinkedIn reads some signs in a post as commands. With a backslash they are only signs. A hashtag stays one.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut before = ' ';
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let hashtag = c == '#' && !before.is_alphanumeric() && rest.peek().is_some_and(|next| next.is_alphanumeric());
        if "|{}@[]()<>#\\*_~".contains(c) && !hashtag {
            out.push('\\');
        }
        out.push(c);
        before = c;
    }
    out
}

/// A password must never go out as a token. LinkedIn does not say what a token looks like, only that it is long.
pub fn check_token(token: &str) -> Result<()> {
    if (40..=4000).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic()) {
        return Ok(());
    }
    Err(Error::new("This is not a LinkedIn access token. It is one long word that the token generator of LinkedIn shows."))
}

pub struct LinkedIn {
    base: String,
    token: String,
    client: reqwest::Client,
    pub account: Account,
    patience: Cell<Duration>,
    pause: Cell<Duration>,
}

fn unreachable(_: reqwest::Error) -> Error {
    Error::new("Dost cannot reach LinkedIn. Check the internet connection.")
}

fn plain(status: u16, body: &Value) -> String {
    match status {
        401 => "LinkedIn did not accept the token. It is too old or somebody ended it. Connect LinkedIn again in Settings.".into(),
        403 => "This token may not do that. It needs the permissions openid, profile and w_member_social.".into(),
        429 => "LinkedIn takes no more requests from this account now. Try again later.".into(),
        426 => "LinkedIn does not support this version of Dost any more. Update Dost.".into(),
        _ => {
            let why: String = body["message"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
            if why.is_empty() { format!("LinkedIn answered with the error {status}.") } else { format!("LinkedIn answered with the error {status}: {why}") }
        }
    }
}

/// The answer as JSON, or what went wrong in words for the user.
async fn read(response: Response) -> Result<Value> {
    let status = response.status();
    let body: Value = response.bytes().await.ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    if status.is_success() { Ok(body) } else { Err(Error::new(plain(status.as_u16(), &body))) }
}

impl LinkedIn {
    /// `base` is `LINKEDIN`, or the imitation in a test.
    pub fn new(base: &str, token: String, account: Account) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // A post that goes to another address on its own, or on an old connection that is already closed, is one that nobody can explain.
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .build()
            .expect("the TLS library starts");
        Self { base: base.into(), token, client, account, patience: Cell::new(PATIENCE), pause: Cell::new(Duration::from_secs(3)) }
    }

    /// For tests: how long LinkedIn can say nothing, and the time between two looks.
    pub fn hurry(&self, patience: Duration, pause: Duration) {
        self.patience.set(patience);
        self.pause.set(pause);
    }

    pub fn pause(&self) -> Duration {
        self.pause.get()
    }

    fn ask(&self, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}{path}", self.base))
            .timeout(self.patience.get())
            .bearer_auth(&self.token)
            .header("LinkedIn-Version", VERSION)
            .header("X-Restli-Protocol-Version", "2.0.0")
    }

    fn send(&self, path: &str, body: &Value) -> RequestBuilder {
        self.ask(Method::POST, path).header("content-type", "application/json").body(body.to_string())
    }

    /// Whose token is this?
    pub async fn who(&self) -> Result<Account> {
        let me = read(self.ask(Method::GET, "/v2/userinfo").send().await.map_err(unreachable)?).await?;
        let word = |key: &str| me[key].as_str().unwrap_or_default().trim().to_owned();
        let account = Account { id: word("sub"), name: word("name") };
        // The number goes in an address, so only the signs that LinkedIn uses.
        if account.id.is_empty() || !account.id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
            return Err(Error::new("LinkedIn did not say whose token this is. Make one with the permissions openid, profile and w_member_social."));
        }
        Ok(account)
    }

    /// The place for a file comes from LinkedIn, and only LinkedIn may get it.
    fn place(&self, given: &Value) -> Result<Url> {
        let wrong = || Error::new("LinkedIn gave no safe place for the file.");
        let url = given.as_str().and_then(|url| Url::parse(url).ok()).ok_or_else(wrong)?;
        let own = url.scheme() == "https" && url.host_str().is_some_and(|host| host == "linkedin.com" || host.ends_with(".linkedin.com"));
        let test = self.base != LINKEDIN && url.as_str().starts_with(&self.base);
        if own || test { Ok(url) } else { Err(wrong()) }
    }

    async fn put(&self, url: Url, bytes: Vec<u8>, with_token: bool) -> Result<Response> {
        let request = self.client.put(url).timeout(UPLOAD).header("content-type", "application/octet-stream").body(bytes);
        let request = if with_token { request.bearer_auth(&self.token) } else { request };
        let response = request.send().await.map_err(|_| Error::new("The file did not arrive at LinkedIn."))?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(Error::new(format!("LinkedIn did not take the file (error {}).", response.status().as_u16())))
        }
    }

    /// Brings the file to LinkedIn and gives its number there. Nothing is public yet.
    pub async fn upload(&self, kind: Kind, bytes: Vec<u8>) -> Result<String> {
        let owner = self.account.urn();
        let (path, name, ask) = match kind {
            Kind::Picture => ("/rest/images", "image", json!({ "owner": owner })),
            Kind::Video => {
                ("/rest/videos", "video", json!({ "owner": owner, "fileSizeBytes": bytes.len(), "uploadCaptions": false, "uploadThumbnail": false }))
            }
        };
        let started =
            read(self.send(&format!("{path}?action=initializeUpload"), &json!({ "initializeUploadRequest": ask })).send().await.map_err(unreachable)?).await?;
        let given = &started["value"];
        let urn = given[name].as_str().filter(|urn| urn.starts_with("urn:li:")).ok_or_else(|| Error::new("LinkedIn gave no number for the file."))?.to_owned();
        match kind {
            Kind::Picture => {
                self.put(self.place(&given["uploadUrl"])?, bytes, true).await?;
            }
            Kind::Video => {
                let mut parts = Vec::new();
                for part in given["uploadInstructions"].as_array().into_iter().flatten() {
                    let number = |key: &str| part[key].as_u64().map(|n| n as usize);
                    let (Some(first), Some(last)) = (number("firstByte"), number("lastByte")) else { continue };
                    let piece = bytes
                        .get(first..=last)
                        .filter(|piece| piece.len() <= PIECE + 1)
                        .ok_or_else(|| Error::new("LinkedIn asked for a wrong part of the video."))?;
                    let done = self.put(self.place(&part["uploadUrl"])?, piece.to_vec(), false).await?;
                    let tag = done.headers().get("etag").and_then(|tag| tag.to_str().ok()).unwrap_or_default();
                    parts.push(tag.trim_matches('"').to_owned());
                }
                let whole = json!({ "finalizeUploadRequest": { "video": urn, "uploadToken": given["uploadToken"].as_str().unwrap_or_default(), "uploadedPartIds": parts } });
                read(self.send("/rest/videos?action=finalizeUpload", &whole).send().await.map_err(unreachable)?).await?;
            }
        }
        let address = format!("{path}/{}", urn.replace(':', "%3A"));
        for _ in 0..LOOKS {
            let now = read(self.ask(Method::GET, &address).send().await.map_err(unreachable)?).await?;
            match now["status"].as_str() {
                Some("AVAILABLE") => return Ok(urn),
                Some("PROCESSING_FAILED") => return Err(Error::new("LinkedIn could not read this file.")),
                _ => rt::sleep(self.pause.get()).await,
            }
        }
        Err(Error::new("LinkedIn needs too long for this file."))
    }

    /// Makes the post public. It never tries a second time.
    pub async fn publish(&self, exact: &Exact, media: Option<&str>) -> Outcome {
        let mut body = json!({
            "author": exact.account.urn(),
            "commentary": escape(&exact.text),
            "visibility": match exact.audience { Audience::Everyone => "PUBLIC", Audience::Connections => "CONNECTIONS" },
            "distribution": { "feedDistribution": "MAIN_FEED", "targetEntities": [], "thirdPartyDistributionChannels": [] },
            "lifecycleState": "PUBLISHED",
            "isReshareDisabledByAuthor": false,
        });
        if let Some(urn) = media {
            body["content"] = json!({ "media": { "id": urn } });
        }
        let response = match self.send("/rest/posts", &body).send().await {
            Ok(response) => response,
            // Without a connection, no word of it went out.
            Err(error) if error.is_connect() => return Outcome::Refused("Dost cannot reach LinkedIn. Check the internet connection.".into()),
            Err(_) => return Outcome::Unsure("LinkedIn did not answer after Dost sent the post.".into()),
        };
        let status = response.status().as_u16();
        let urn = response.headers().get("x-restli-id").and_then(|id| id.to_str().ok()).unwrap_or_default().to_owned();
        match status {
            200..=299 if link(&urn).is_some() => Outcome::Posted(urn),
            200..=299 => Outcome::Unsure("LinkedIn took the post and did not say its address.".into()),
            // These say that the other side gave up in the middle.
            408 | 409 | 500.. => Outcome::Unsure(format!("LinkedIn answered with the error {status} after Dost sent the post.")),
            _ => Outcome::Refused(read(response).await.err().map_or_else(|| "LinkedIn refused the post.".into(), |e| e.to_string())),
        }
    }

    /// Looks for the post among the newest ones of the user. An error means that this token may not look, and that is normal: LinkedIn gives
    /// that permission only to some programs.
    pub async fn find(&self, exact: &Exact, since: i64) -> Result<Option<String>> {
        let author = exact.account.urn().replace(':', "%3A");
        let request = self.ask(Method::GET, &format!("/rest/posts?author={author}&q=author&count=10&sortBy=LAST_MODIFIED")).header("X-RestLi-Method", "FINDER");
        let found = read(request.send().await.map_err(unreachable)?).await?;
        let text = escape(&exact.text);
        // The clock of this computer can be a little wrong.
        let same = |post: &&Value| post["commentary"] == text.as_str() && post["createdAt"].as_i64().is_some_and(|at| at >= since - 60_000);
        Ok(found["elements"]
            .as_array()
            .into_iter()
            .flatten()
            .find(same)
            .and_then(|post| post["id"].as_str().filter(|urn| link(urn).is_some()).map(str::to_owned)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_are_only_signs_and_a_hashtag_stays_a_hashtag() {
        assert_eq!(escape("Demo (v1.0) by @asha #DostApp"), "Demo \\(v1.0\\) by \\@asha #DostApp");
        assert_eq!(escape("C# is # 1, a_b *so* #नमस्ते"), "C\\# is \\# 1, a\\_b \\*so\\* #नमस्ते");
        assert_eq!(escape("a\\b {x|y}"), "a\\\\b \\{x\\|y\\}");
    }

    #[test]
    fn only_a_number_from_linkedin_makes_a_link() {
        assert_eq!(link("urn:li:share:68447").unwrap(), "https://www.linkedin.com/feed/update/urn:li:share:68447/");
        assert!(link("urn:li:ugcPost:1").is_some());
        for wrong in ["", "urn:li:share:", "urn:li:share:1/../x", "urn:li:person:1", "https://evil.example"] {
            assert!(link(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_password_is_no_token() {
        assert!(check_token(&"A".repeat(200)).is_ok());
        for wrong in ["", "hunter2", "a short sentence with several words that is long", &"ü".repeat(60)] {
            assert!(check_token(wrong).is_err(), "{wrong}");
        }
    }
}
