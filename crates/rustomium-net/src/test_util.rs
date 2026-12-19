//! Local mock HTTP server helpers shared by the crate's async tests.

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// A local `HTTP` server bound to an ephemeral loopback port.
pub(crate) struct MockServer {
    pub(crate) base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    connections: Arc<AtomicUsize>,
    handle: JoinHandle<()>,
}

impl MockServer {
    /// Builds a full URL for `path` on this server.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    /// Returns how many connections the server has accepted.
    pub(crate) fn connection_count(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    /// Returns the request target (`path` and query) for every request.
    pub(crate) fn request_targets(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap_or_else(PoisonError::into_inner);
        requests
            .iter()
            .filter_map(|raw| raw.lines().next())
            .filter_map(|line| line.split_whitespace().nth(1))
            .map(str::to_owned)
            .collect()
    }

    /// Returns the first raw request received, if any.
    pub(crate) fn first_request(&self) -> Option<String> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .first()
            .cloned()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

/// Spawns a local server that answers every request with a fixed body.
pub(crate) async fn spawn_static_server(
    body: &'static str,
    content_type: &'static str,
) -> MockServer {
    spawn_server(move |_target, mut stream| async move {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
    })
    .await
}

/// Spawns a local server that streams chunks with a delay between each chunk.
pub(crate) async fn spawn_chunked_server(
    chunks: Vec<&'static [u8]>,
    delay: Duration,
) -> MockServer {
    let total: usize = chunks.iter().map(|chunk| chunk.len()).sum();
    spawn_server(move |_target, mut stream| {
        let chunks = chunks.clone();
        async move {
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
            );
            if stream.write_all(headers.as_bytes()).await.is_err() {
                return;
            }
            for chunk in chunks {
                if stream.write_all(chunk).await.is_err() {
                    return;
                }
                if stream.flush().await.is_err() {
                    return;
                }
                tokio::time::sleep(delay).await;
            }
            let _ = stream.shutdown().await;
        }
    })
    .await
}

async fn spawn_server<F, Fut>(handler: F) -> MockServer
where
    F: Fn(String, TcpStream) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback listener");
    let address = listener.local_addr().expect("read listener address");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let connections = Arc::new(AtomicUsize::new(0));
    let handler = Arc::new(handler);

    let log = Arc::clone(&requests);
    let accepted = Arc::clone(&connections);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _peer)) = listener.accept().await else {
                break;
            };
            accepted.fetch_add(1, Ordering::SeqCst);
            let log = Arc::clone(&log);
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let raw = read_request_head(&mut stream).await;
                let target = raw
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_owned();
                {
                    let mut guard = log.lock().unwrap_or_else(PoisonError::into_inner);
                    guard.push(raw);
                }
                handler(target, stream).await;
            });
        }
    });

    MockServer {
        base_url: format!("http://{address}"),
        requests,
        connections,
        handle,
    }
}

async fn read_request_head(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut buffer = [0_u8; 1024];
    while let Ok(read) = stream.read(&mut buffer).await {
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
        if request.windows(4).any(|window| window == b"\r\n\r\n") || request.len() > 64 * 1024 {
            break;
        }
    }
    String::from_utf8_lossy(&request).into_owned()
}
