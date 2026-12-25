//! Serves the practice pages and remembers what happened on them, so a test can check the result and not the words of Dost.
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::{io::BufReader, net::TcpListener, task::AbortHandle};

use crate::{
    http::{self, Response},
    root,
};

pub struct Site {
    pub url: String,
    events: Arc<Mutex<Vec<Value>>>,
    server: AbortHandle,
}

impl Site {
    pub async fn serve() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let events = Arc::new(Mutex::new(Vec::new()));
        let shared = events.clone();
        let server = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let events = shared.clone();
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = http::read(&mut stream).await else { return };
                    let response = if request.method == "POST" {
                        events.lock().unwrap().extend(serde_json::from_slice::<Value>(&request.body).ok());
                        Response { status: 204, kind: "text/plain", body: vec![] }
                    } else {
                        let file = request.path.rsplit('/').next().filter(|f| f.ends_with(".html") && !f.contains('\\'));
                        let page = file.and_then(|f| std::fs::read(root().join("tests/pages").join(f)).ok());
                        Response {
                            status: if page.is_some() { 200 } else { 404 },
                            kind: "text/html; charset=utf-8",
                            body: page.unwrap_or_else(|| b"Not found".to_vec()),
                        }
                    };
                    http::write(&mut stream, response).await;
                });
            }
        });
        Self { url, events, server: server.abort_handle() }
    }

    /// Everything that the page told, in order.
    pub fn events(&self) -> Vec<Value> {
        self.events.lock().unwrap().clone()
    }

    pub fn all(&self, key: &str) -> Vec<Value> {
        self.events.lock().unwrap().iter().filter_map(|e| e.get(key).cloned()).collect()
    }

    pub fn last(&self, key: &str) -> Option<Value> {
        self.all(key).pop()
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.server.abort();
    }
}
