//! The one place that talks HTTP to Sarvam: key header, error text and retries.
use std::{cell::Cell, time::Duration};

use futures_util::{StreamExt, stream, stream::LocalBoxStream};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{Error, Result, Signal, rt, settings::Settings, until};

const RETRIES: u32 = 2;

// All of Dost runs on one thread, so this needs no lock.
thread_local!(static LIMITED: Cell<u32> = const { Cell::new(0) });

/// How often Sarvam said "too many requests". The evaluation shows it, because each one makes a time longer.
pub fn limited() -> u32 {
    LIMITED.get()
}

fn plain(status: u16) -> Option<&'static str> {
    Some(match status {
        401 | 403 => "Sarvam did not accept the API key. Check it in Dost settings.",
        402 => "The Sarvam account has no credits left.",
        429 => "Sarvam is receiving too many requests. Try again in a minute.",
        _ => return None,
    })
}

enum Body {
    Http(reqwest::Response),
    Bytes(Vec<u8>),
}

/// An answer from Sarvam, or from a test.
pub struct Reply {
    pub status: u16,
    retry_after: Option<f64>,
    body: Body,
}

impl Reply {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self { status, retry_after: None, body: Body::Bytes(body.into()) }
    }

    pub fn after(self, seconds: f64) -> Self {
        Self { retry_after: Some(seconds), ..self }
    }

    pub async fn json<T: DeserializeOwned>(self) -> Result<T> {
        let bytes = match self.body {
            Body::Http(response) => response.bytes().await.map_err(network)?.to_vec(),
            Body::Bytes(bytes) => bytes,
        };
        serde_json::from_slice(&bytes).map_err(|_| Error::new("Sarvam sent an answer that Dost does not understand."))
    }

    pub fn into_stream(self) -> LocalBoxStream<'static, Result<Vec<u8>>> {
        match self.body {
            Body::Http(response) => response.bytes_stream().map(|chunk| chunk.map(Into::into).map_err(network)).boxed_local(),
            Body::Bytes(bytes) => stream::iter([Ok(bytes)]).boxed_local(),
        }
    }
}

fn network(error: reqwest::Error) -> Error {
    let _ = error; // It can contain the address, which says nothing to the user.
    Error::new("Dost cannot reach Sarvam. Check the internet connection.")
}

/// Android gives its TLS only to Java. There every client brings its own, with the authorities that Mozilla trusts.
pub fn trusted(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    #[cfg(target_os = "android")]
    let builder = {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default(); // An error means that it is already there.
        builder.tls_certs_only(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|c| reqwest::Certificate::from_der(c).ok()))
    };
    builder
}

/// `_quiet`: how long the other side can say nothing.
fn make_client(_quiet: Duration) -> reqwest::Client {
    let builder = reqwest::Client::builder();
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder.connect_timeout(Duration::from_secs(10)).read_timeout(_quiet).tcp_nodelay(true);
    trusted(builder).build().expect("the TLS library starts")
}

pub(crate) fn client() -> reqwest::Client {
    thread_local!(static CLIENT: reqwest::Client = make_client(Duration::from_secs(300)));
    CLIENT.with(Clone::clone) // It shares its connections, so the next request does not connect again.
}

/// Connects while the user still talks, so that the first request does not wait for it. It sends no key.
#[cfg(not(target_arch = "wasm32"))]
pub async fn warm(settings: &Settings) {
    let _ = client().get(&settings.api_base).send().await;
}

pub async fn post(settings: &Settings, path: &str, body: &impl Serialize, signal: Option<&Signal>, session: Option<&str>) -> Result<Reply> {
    let body = serde_json::to_vec(body)?;
    let build = || {
        let request = client().post(format!("{}{path}", settings.api_base)).header("content-type", "application/json").body(body.clone());
        match session {
            Some(session) => request.header("x-session-affinity", session),
            None => request,
        }
    };
    request(settings, build, signal).await
}

/// A body that is not JSON, such as a form with a file.
pub async fn post_as(settings: &Settings, path: &str, content_type: &str, body: Vec<u8>) -> Result<Reply> {
    let build = || client().post(format!("{}{path}", settings.api_base)).header("content-type", content_type).body(body.clone());
    request(settings, build, None).await
}

pub async fn get(settings: &Settings, path: &str) -> Result<Reply> {
    let build = || client().get(format!("{}{path}", settings.api_base));
    request(settings, build, None).await
}

pub async fn delete(settings: &Settings, path: &str) -> Result<Reply> {
    let build = || client().delete(format!("{}{path}", settings.api_base));
    request(settings, build, None).await
}

/// Dost sends a file only to a safe address, or to the same place as everything else, as in a test.
fn is_safe(settings: &Settings, url: &str) -> bool {
    let of = |text: &str| url::Url::parse(text).ok();
    let (Some(url), base) = (of(url), of(&settings.api_base)) else { return false };
    url.scheme() == "https" || base.is_some_and(|base| (base.scheme(), base.host_str(), base.port()) == (url.scheme(), url.host_str(), url.port()))
}

const PLACE: &str = "Sarvam's place for files does not answer. Please try again.";

/// Puts a file at an address that Sarvam made for it. The address has its own permission, so the key stays here.
pub async fn put(settings: &Settings, url: &str, file: Vec<u8>) -> Result<()> {
    if !is_safe(settings, url) {
        return Err(Error::new(PLACE));
    }
    // A long recording needs minutes on a slow line, and the other side says nothing in that time.
    let request = make_client(Duration::from_secs(30 * 60)).put(url).body(file);
    // The storage of Azure wants to know the kind of file. The one of Amazon refuses a word that it did not sign.
    let azure = url::Url::parse(url).is_ok_and(|url| url.host_str().is_some_and(|host| host.ends_with(".blob.core.windows.net")));
    let request = if azure { request.header("x-ms-blob-type", "BlockBlob") } else { request };
    let response = request.send().await.map_err(network)?;
    if response.status().is_success() { Ok(()) } else { Err(Error::new(PLACE)) }
}

/// Gets a file from an address that Sarvam made for it.
pub async fn fetch(settings: &Settings, url: &str) -> Result<Reply> {
    if !is_safe(settings, url) {
        return Err(Error::new(PLACE));
    }
    let response = client().get(url).send().await.map_err(network)?;
    if response.status().is_success() { Ok(Reply { status: 200, retry_after: None, body: Body::Http(response) }) } else { Err(Error::new(PLACE)) }
}

async fn request(settings: &Settings, build: impl Fn() -> reqwest::RequestBuilder, signal: Option<&Signal>) -> Result<Reply> {
    let send = || async {
        let response = build().header("api-subscription-key", &settings.api_key).send().await.map_err(network)?;
        Ok(Reply {
            status: response.status().as_u16(),
            retry_after: response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.trim().parse().ok()),
            body: Body::Http(response),
        })
    };
    let work = post_with(settings, send, rt::sleep);
    match signal {
        Some(signal) => until(signal, work).await,
        None => work.await,
    }
}

/// The rules, without the network: `send` makes one request and `wait` passes the time between two of them.
pub async fn post_with(settings: &Settings, mut send: impl AsyncFnMut() -> Result<Reply>, mut wait: impl AsyncFnMut(Duration)) -> Result<Reply> {
    if settings.api_key.is_empty() {
        return Err(Error::Sarvam { status: 401, message: "Add your Sarvam API key in Dost settings.".into(), request_id: None });
    }
    let mut attempt = 0;
    loop {
        let reply = match send().await {
            // A connection that was open for a long time can be dead. The next attempt makes a new one.
            // A phone also changes between networks, and that takes a moment.
            Err(_) if attempt < 2 => {
                wait(Duration::from_millis([100, 1500][attempt as usize])).await;
                attempt += 1;
                continue;
            }
            reply => reply?,
        };
        let status = reply.status;
        if (200..300).contains(&status) {
            return Ok(reply);
        }
        if status == 429 {
            LIMITED.set(LIMITED.get() + 1);
        }
        if matches!(status, 429 | 502 | 503) && attempt < RETRIES {
            let after = reply.retry_after.filter(|s| *s > 0.0).map_or(0.4 * f64::from(1 << attempt), |s| s.min(10.0));
            wait(Duration::from_secs_f64(after)).await;
            attempt += 1;
            continue;
        }
        let detail: Value = reply.json().await.unwrap_or_default();
        let text = |key: &str| detail["error"][key].as_str().map(str::to_owned);
        let message = plain(status).map(str::to_owned).or_else(|| text("message")).unwrap_or_else(|| format!("Sarvam returned {status}."));
        return Err(Error::Sarvam { status, message, request_id: text("request_id") });
    }
}
