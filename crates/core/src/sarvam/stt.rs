//! Saaras v4 over the realtime WebSocket. The key travels as a subprotocol, as the docs describe,
//! because the WebSocket of a browser cannot set headers.
use std::rc::Rc;

use serde::Deserialize;
use tokio::sync::oneshot;
use url::Url;

use crate::{
    Error, Result,
    settings::{Model, Settings},
    usage::{self, Count},
};

/// The silence that ends a sentence, in ms. An older person often stops in the middle to find a word.
const SILENCE: &str = "700";
const ELDER_SILENCE: &str = "1400";

const END: &str = r#"{"event":"end"}"#;

/// 16-bit sound at 16 kHz: 32 bytes are one millisecond.
fn count_sound(pcm: &[u8]) {
    usage::count(usage::SAARAS, Count { ms: pcm.len() as u64 / 32, ..Count::default() });
}

fn count_opened() {
    usage::count(usage::SAARAS, Count { requests: 1, ..Count::default() });
}

pub fn stt_url(settings: &Settings) -> Result<Url> {
    let wrong = || Error::new("The address of Sarvam is not valid.");
    let mut url = Url::parse(&settings.api_base.replacen("http", "ws", 1)).and_then(|u| u.join("/speech-to-text-realtime/ws")).map_err(|_| wrong())?;
    url.query_pairs_mut().extend_pairs([
        ("model", "saaras:v4"),
        ("language_code", if settings.language.is_empty() { "auto" } else { &settings.language }),
        ("mode", "codemix"),
        ("stream_type", "fast"),
        ("endpointing", "vad"),
        ("silence_duration_ms", if settings.elder { ELDER_SILENCE } else { SILENCE }),
        ("encoding", "linear16"),
        ("sample_rate", "16000"),
    ]);
    Ok(url)
}

pub fn protocol(settings: &Settings) -> String {
    format!("api-subscription-key.{}", settings.api_key)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    SpeechStart,
    Partial(String),
    Final { text: String, language: Option<String> },
    Error(String),
    Closed,
}

pub type Handler = Rc<dyn Fn(Heard)>;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Event {
    event: String,
    text: String,
    language: Option<String>,
    is_fatal: bool,
    code: serde_json::Value,
    message: String,
}

/// What the messages of Sarvam mean. The socket that carries them is below, one for each system.
pub struct Conversation {
    ready: Option<oneshot::Sender<Result<()>>>,
    begun: bool,
    failure: String,
    handler: Handler,
}

impl Conversation {
    /// The receiver resolves when Sarvam is ready for audio, or refuses.
    pub fn new(handler: Handler) -> (Self, oneshot::Receiver<Result<()>>) {
        let (ready, opened) = oneshot::channel();
        (Self { ready: Some(ready), begun: false, failure: String::new(), handler }, opened)
    }

    pub fn message(&mut self, data: &str) {
        let Ok(event) = serde_json::from_str::<Event>(data) else { return };
        match event.event.as_str() {
            "session.begin" => {
                self.begun = true;
                if let Some(ready) = self.ready.take() {
                    let _ = ready.send(Ok(()));
                }
            }
            "vad.speech_start" => (self.handler)(Heard::SpeechStart),
            "transcript.partial" => (self.handler)(Heard::Partial(event.text)),
            "transcript.final" if !event.text.trim().is_empty() => {
                (self.handler)(Heard::Final { text: event.text.trim().to_owned(), language: event.language.filter(|l| !l.is_empty()) });
            }
            // Only after `finish`: everything that was said has arrived.
            "session.end" if std::mem::take(&mut self.begun) => (self.handler)(Heard::Closed),
            "error" if event.is_fatal => self.failure = event.message,
            "error" => log(&format!("Saaras: {} {}", event.code, event.message)),
            _ => {}
        }
    }

    pub fn closed(&mut self, code: u16, reason: &str) {
        let message =
            [self.failure.as_str(), reason].into_iter().find(|s| !s.is_empty()).map_or_else(|| format!("Speech connection closed ({code})."), str::to_owned);
        if let Some(ready) = self.ready.take() {
            let _ = ready.send(Err(Error::Other(message)));
        } else if std::mem::take(&mut self.begun) {
            if !self.failure.is_empty() {
                (self.handler)(Heard::Error(message));
            }
            (self.handler)(Heard::Closed);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn log(text: &str) {
    eprintln!("{text}");
}

#[cfg(target_arch = "wasm32")]
fn log(text: &str) {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = console)]
        fn warn(text: &str);
    }
    warn(text);
}

pub use socket::{Stt, open_stt};

#[cfg(not(target_arch = "wasm32"))]
mod socket {
    use futures_util::{SinkExt, StreamExt};
    use tokio::sync::mpsc;
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
    };

    use super::*;

    /// An open session. Closes when it is dropped.
    pub struct Stt(mpsc::UnboundedSender<Message>);

    impl Stt {
        pub fn send(&self, pcm: Vec<u8>) {
            count_sound(&pcm);
            let _ = self.0.send(Message::binary(pcm));
        }

        /// No more sound comes. Sarvam sends the last words and then `Heard::Closed`.
        pub fn finish(&self) {
            let _ = self.0.send(Message::text(END));
        }
    }

    pub async fn open_stt(settings: &Settings, handler: Handler) -> Result<Stt> {
        settings.need(Model::Saaras)?;
        let mut request = stt_url(settings)?.as_str().into_client_request().map_err(|e| Error::new(e.to_string()))?;
        let key = HeaderValue::from_str(&protocol(settings)).map_err(|_| Error::new("Sarvam did not accept the API key. Check it in Dost settings."))?;
        request.headers_mut().insert("sec-websocket-protocol", key);
        #[cfg(target_os = "android")]
        let _ = crate::sarvam::http::client(); // It chooses the TLS that the socket needs too.
        let (socket, _) = connect_async(request).await.map_err(|_| Error::new("Speech connection closed (1006)."))?;

        let (mut sink, mut stream) = socket.split();
        let (sender, mut audio) = mpsc::unbounded_channel::<Message>();
        let (mut conversation, opened) = Conversation::new(handler);
        crate::rt::spawn(async move {
            let (code, reason) = loop {
                tokio::select! {
                    message = audio.recv() => match message {
                        Some(message) => if sink.send(message).await.is_err() { break (1006, String::new()) },
                        None => {
                            // Nobody listens any more.
                            let _ = sink.send(Message::text(END)).await;
                            let _ = sink.close().await;
                            break (1000, String::new());
                        }
                    },
                    message = stream.next() => match message {
                        Some(Ok(Message::Text(text))) => conversation.message(&text),
                        Some(Ok(Message::Close(frame))) => break frame.map_or((1005, String::new()), |f| (f.code.into(), f.reason.to_string())),
                        Some(Ok(_)) => {}
                        Some(Err(_)) | None => break (1006, String::new()),
                    },
                }
            };
            conversation.closed(code, &reason);
        });
        opened.await.map_err(|_| Error::new("Speech connection closed (1006)."))??;
        count_opened();
        Ok(Stt(sender))
    }
}

#[cfg(target_arch = "wasm32")]
mod socket {
    use std::cell::RefCell;

    use wasm_bindgen::{JsCast, prelude::Closure};
    use web_sys::{BinaryType, CloseEvent, MessageEvent, WebSocket};

    use super::*;

    /// An open session. Closes when it is dropped.
    pub struct Stt {
        socket: WebSocket,
        _on_message: Closure<dyn FnMut(MessageEvent)>,
        _on_close: Closure<dyn FnMut(CloseEvent)>,
    }

    impl Stt {
        pub fn send(&self, pcm: Vec<u8>) {
            if self.socket.ready_state() == WebSocket::OPEN {
                count_sound(&pcm);
                let _ = self.socket.send_with_u8_array(&pcm);
            }
        }

        /// No more sound comes. Sarvam sends the last words and then `Heard::Closed`.
        pub fn finish(&self) {
            if self.socket.ready_state() == WebSocket::OPEN {
                let _ = self.socket.send_with_str(END);
            }
        }
    }

    impl Drop for Stt {
        fn drop(&mut self) {
            self.socket.set_onmessage(None);
            self.socket.set_onclose(None);
            if self.socket.ready_state() == WebSocket::OPEN {
                let _ = self.socket.send_with_str(END);
            }
            let _ = self.socket.close();
        }
    }

    pub async fn open_stt(settings: &Settings, handler: Handler) -> Result<Stt> {
        settings.need(Model::Saaras)?;
        let socket = WebSocket::new_with_str(stt_url(settings)?.as_str(), &protocol(settings))
            .map_err(|_| Error::new("Sarvam did not accept the API key. Check it in Dost settings."))?;
        socket.set_binary_type(BinaryType::Arraybuffer);
        let (conversation, opened) = Conversation::new(handler);
        let conversation = Rc::new(RefCell::new(conversation));
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new({
            let conversation = conversation.clone();
            move |event: MessageEvent| {
                if let Some(text) = event.data().as_string() {
                    conversation.borrow_mut().message(&text);
                }
            }
        });
        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| conversation.borrow_mut().closed(event.code(), &event.reason()));
        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        let session = Stt { socket, _on_message: on_message, _on_close: on_close };
        opened.await.map_err(|_| Error::new("Speech connection closed (1006)."))??;
        count_opened();
        Ok(session)
    }
}
