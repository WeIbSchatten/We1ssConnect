//! A local HTTP server that answers from a queue and remembers what it was asked.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use app_core::error::Result;
use app_core::state::Store;
use app_core::subscription::ShareLinks;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

#[derive(Default)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, &'static str)>,
    pub body: String,
    /// The answer waits until the other end fires.
    pub gate: Option<oneshot::Receiver<()>>,
}

pub fn reply(status: u16, body: impl Into<String>) -> Reply {
    Reply {
        status,
        body: body.into(),
        ..Reply::default()
    }
}

impl Reply {
    pub fn header(mut self, name: &'static str, value: &'static str) -> Self {
        self.headers.push((name, value));
        self
    }
}

#[derive(Debug, Clone)]
pub struct Asked {
    /// "POST /portal/api/login"
    pub line: String,
    pub head: String,
    pub body: String,
}

impl Asked {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|l| {
            let (key, value) = l.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }
}

#[derive(Clone)]
pub struct TestServer {
    pub base: String,
    replies: Arc<Mutex<VecDeque<Reply>>>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl TestServer {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = Self {
            base,
            replies: Arc::default(),
            asked: Arc::default(),
        };
        let accept = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(accept.clone().serve(stream));
            }
        });
        server
    }

    pub fn push(&self, reply: Reply) {
        self.replies.lock().unwrap().push_back(reply);
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }

    pub fn lines(&self) -> Vec<String> {
        self.asked().into_iter().map(|a| a.line).collect()
    }

    async fn serve(self, mut stream: TcpStream) {
        let mut raw = Vec::new();
        let (head, mut body) = loop {
            if stream.read_buf(&mut raw).await.unwrap_or(0) == 0 {
                return;
            }
            let text = String::from_utf8_lossy(&raw).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                break (head.to_string(), body.as_bytes().to_vec());
            }
        };
        let mut asked = Asked {
            line: String::new(),
            head,
            body: String::new(),
        };
        let length: usize = asked.header("content-length").map_or(0, |v| v.parse().unwrap());
        while body.len() < length {
            stream.read_buf(&mut body).await.unwrap();
        }
        asked.body = String::from_utf8(body).unwrap();
        asked.line = asked
            .head
            .lines()
            .next()
            .unwrap()
            .trim_end_matches(" HTTP/1.1")
            .to_string();
        self.asked.lock().unwrap().push(asked);
        let Some(reply) = self.replies.lock().unwrap().pop_front() else {
            return;
        };
        if let Some(gate) = reply.gate {
            let _ = gate.await;
        }
        let mut answer = format!(
            "HTTP/1.1 {} X\r\nConnection: close\r\nContent-Length: {}\r\n",
            reply.status,
            reply.body.len()
        );
        for (name, value) in reply.headers {
            answer += &format!("{name}: {value}\r\n");
        }
        answer += "\r\n";
        answer += &reply.body;
        let _ = stream.write_all(answer.as_bytes()).await;
        let _ = stream.shutdown().await;
    }
}

/// Reads "protocol://…#name" lines the way Xray's converter names them.
pub struct FakeLinks;

impl ShareLinks for FakeLinks {
    async fn convert(&self, text: &str) -> Result<Value> {
        let outbounds: Vec<Value> = text
            .lines()
            .filter(|l| l.contains("://") && !l.starts_with("tg:") && !l.contains("t.me/"))
            .map(|l| json!({"protocol": l.split("://").next(), "tag": l.split('#').nth(1)}))
            .collect();
        Ok(json!({"outbounds": outbounds}))
    }
}

pub struct Files {
    pub dir: tempfile::TempDir,
    pub path: PathBuf,
}

pub fn files() -> Files {
    let dir = tempfile::tempdir().unwrap();
    Files {
        path: dir.path().join("store.json"),
        dir,
    }
}

pub fn store_in(files: &Files) -> Store {
    Store::open(&files.path).unwrap()
}
