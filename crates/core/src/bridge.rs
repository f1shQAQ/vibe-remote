//! Local approval service. Agents ask, the pad answers. "none" always means: show your own prompt.
use axum::{extract::State, http::HeaderMap, http::StatusCode, routing::post, Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// A request that just appeared may not have been read yet.
const READ_GUARD: Duration = Duration::from_millis(600);
/// After a request ends, a late press must not turn into a key press in the program in front.
const AFTER_GUARD: Duration = Duration::from_millis(1000);
const MAX_DETAIL: usize = 6000;

pub fn random_token() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("system random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub agent: String,
    pub project: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shown {
    pub id: u64,
    #[serde(flatten)]
    pub request: Request,
    pub truncated: bool,
    /// How many more are waiting behind this one.
    pub more: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Decided,
    /// Swallowed: too soon after a request appeared or ended.
    Ignored,
    /// No request is waiting; the press may be used for something else.
    Free,
}

struct Pending {
    id: u64,
    request: Request,
    truncated: bool,
    answer: oneshot::Sender<Decision>,
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Pending>,
    next_id: u64,
    shown_at: Option<Instant>,
    ended_at: Option<Instant>,
}

type OnChange = Box<dyn Fn(Option<Shown>, bool) + Send + Sync>;

pub struct Hub {
    queue: Mutex<Queue>,
    on_change: OnChange,
    /// Set by the pad loop: a pad is connected, was used recently, and mapping is not paused.
    pub available: AtomicBool,
    pub wait_secs: AtomicU64,
}

impl Hub {
    /// `on_change(front, is_new)` is called whenever the visible request changes.
    pub fn new(on_change: impl Fn(Option<Shown>, bool) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            queue: Default::default(),
            on_change: Box::new(on_change),
            available: AtomicBool::new(false),
            wait_secs: AtomicU64::new(45),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn front(&self) -> Option<Shown> {
        front(&self.lock())
    }

    /// Answers the visible request from the pad.
    pub fn press(&self, allow: bool) -> Press {
        let q = self.lock();
        let recent = |t: Option<Instant>, d: Duration| t.is_some_and(|t| t.elapsed() < d);
        if q.items.is_empty() {
            return if recent(q.ended_at, AFTER_GUARD) { Press::Ignored } else { Press::Free };
        }
        if recent(q.shown_at, READ_GUARD) {
            return Press::Ignored;
        }
        let id = q.items[0].id;
        self.finish(q, id, Some(if allow { Decision::Allow } else { Decision::Deny }));
        Press::Decided
    }

    /// Answers one specific request, e.g. by mouse. False if it is gone.
    pub fn decide(&self, id: u64, decision: Decision) -> bool {
        self.finish(self.lock(), id, Some(decision))
    }

    fn finish(&self, mut q: MutexGuard<'_, Queue>, id: u64, decision: Option<Decision>) -> bool {
        let Some(i) = q.items.iter().position(|p| p.id == id) else { return false };
        let item = q.items.remove(i).unwrap();
        let now = Instant::now();
        q.ended_at = Some(now);
        if i == 0 {
            q.shown_at = Some(now);
        }
        let shown = front(&q);
        drop(q);
        if let Some(d) = decision {
            let _ = item.answer.send(d);
        }
        let is_new = i == 0 && shown.is_some();
        (self.on_change)(shown, is_new);
        true
    }

    async fn ask(self: Arc<Self>, mut request: Request) -> Decision {
        if !self.available.load(Relaxed) {
            return Decision::None;
        }
        let truncated = request.detail.chars().count() > MAX_DETAIL;
        if truncated {
            request.detail = request.detail.chars().take(MAX_DETAIL).collect();
        }
        let (answer, answered) = oneshot::channel();
        let (id, shown, first) = {
            let mut q = self.lock();
            q.next_id += 1;
            let id = q.next_id;
            q.items.push_back(Pending { id, request, truncated, answer });
            let first = q.items.len() == 1;
            if first {
                q.shown_at = Some(Instant::now());
            }
            (id, front(&q), first)
        };
        // Runs on answer, on timeout, and when the agent hangs up and this future is dropped.
        let _guard = Guard { hub: self.clone(), id };
        (self.on_change)(shown, first);
        let wait = Duration::from_secs(self.wait_secs.load(Relaxed));
        tokio::time::timeout(wait, answered).await.ok().and_then(Result::ok).unwrap_or(Decision::None)
    }
}

fn front(q: &Queue) -> Option<Shown> {
    q.items.front().map(|p| Shown { id: p.id, request: p.request.clone(), truncated: p.truncated, more: q.items.len() - 1 })
}

struct Guard {
    hub: Arc<Hub>,
    id: u64,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.hub.finish(self.hub.lock(), self.id, None);
    }
}

#[derive(Clone)]
struct App {
    hub: Arc<Hub>,
    token: Arc<str>,
}

#[derive(Serialize, Deserialize)]
pub struct Reply {
    pub decision: Decision,
}

async fn approvals(State(app): State<App>, headers: HeaderMap, Json(request): Json<Request>) -> Result<Json<Reply>, StatusCode> {
    let given = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if given != Some(&*app.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(Json(Reply { decision: app.hub.ask(request).await }))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Address {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

/// The service stops, and its address file goes away, when this is dropped.
pub struct Server {
    pub address: Address,
    file: Option<std::path::PathBuf>,
    runtime: Option<tokio::runtime::Runtime>,
}

pub fn serve(hub: Arc<Hub>, file: Option<std::path::PathBuf>) -> std::io::Result<Server> {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    let address = Address { port: listener.local_addr()?.port(), token: random_token(), pid: std::process::id() };
    let app = App { hub, token: address.token.as_str().into() };
    let router = Router::new().route("/v1/approvals", post(approvals)).with_state(app);
    runtime.spawn(async move { axum::serve(listener, router).await });
    if let Some(f) = &file {
        crate::paths::write_atomic(f, &serde_json::to_string(&address)?)?;
        #[cfg(unix)]
        std::fs::set_permissions(f, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    }
    Ok(Server { address, file, runtime: Some(runtime) })
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
        if let Some(r) = self.runtime.take() {
            r.shutdown_background();
        }
    }
}

/// Used by the hook program. Plain HTTP over a socket, so proxy settings cannot get in the way.
pub fn ask(address: &Address, request: &Request, wait: Duration) -> Option<Decision> {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, address.port).into(), Duration::from_millis(800)).ok()?;
    s.set_read_timeout(Some(wait)).ok()?;
    let body = serde_json::to_string(request).ok()?;
    let message = format!(
        "POST /v1/approvals HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        address.token,
        body.len()
    );
    s.write_all(message.as_bytes()).ok()?;
    let mut text = String::new();
    s.read_to_string(&mut text).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.1 200") {
        return None;
    }
    serde_json::from_str::<Reply>(body).ok().map(|r| r.decision)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(title: &str) -> Request {
        Request { agent: "test".into(), title: title.into(), ..Default::default() }
    }

    fn setup() -> (Arc<Hub>, Server) {
        let hub = Hub::new(|_, _| {});
        hub.available.store(true, Relaxed);
        let server = serve(hub.clone(), None).unwrap();
        (hub, server)
    }

    fn ask_in_thread(a: &Address, title: &str) -> std::thread::JoinHandle<Option<Decision>> {
        let (a, r) = (a.clone(), request(title));
        std::thread::spawn(move || ask(&a, &r, Duration::from_secs(10)))
    }

    fn until(f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn answers_one_at_a_time_with_guards() {
        let (hub, server) = setup();
        assert_eq!(hub.press(true), Press::Free);
        let first = ask_in_thread(&server.address, "one");
        until(|| hub.front().is_some());
        let second = ask_in_thread(&server.address, "two");
        until(|| hub.front().is_some_and(|f| f.more == 1));
        assert_eq!(hub.press(true), Press::Ignored, "just appeared");
        std::thread::sleep(READ_GUARD);
        assert_eq!(hub.press(true), Press::Decided);
        assert_eq!(first.join().unwrap(), Some(Decision::Allow));
        assert_eq!(hub.front().unwrap().request.title, "two");
        assert_eq!(hub.press(true), Press::Ignored, "the next one needs its own look");
        std::thread::sleep(READ_GUARD);
        assert_eq!(hub.press(false), Press::Decided);
        assert_eq!(second.join().unwrap(), Some(Decision::Deny));
        assert_eq!(hub.press(false), Press::Ignored, "late press");
        std::thread::sleep(AFTER_GUARD);
        assert_eq!(hub.press(false), Press::Free);
    }

    #[test]
    fn falls_back_when_unavailable_or_slow() {
        let (hub, server) = setup();
        hub.wait_secs.store(0, Relaxed);
        assert_eq!(ask(&server.address, &request("slow"), Duration::from_secs(5)), Some(Decision::None));
        assert!(hub.front().is_none());
        hub.available.store(false, Relaxed);
        hub.wait_secs.store(30, Relaxed);
        assert_eq!(ask(&server.address, &request("no pad"), Duration::from_secs(5)), Some(Decision::None));
    }

    #[test]
    fn agent_hanging_up_removes_the_request() {
        let (hub, server) = setup();
        let a = server.address.clone();
        let t = std::thread::spawn(move || ask(&a, &request("gone"), Duration::from_millis(300)));
        until(|| hub.front().is_some());
        assert_eq!(t.join().unwrap(), None);
        until(|| hub.front().is_none());
    }

    #[test]
    fn needs_the_token_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bridge.json");
        let hub = Hub::new(|_, _| {});
        hub.available.store(true, Relaxed);
        let server = serve(hub.clone(), Some(file.clone())).unwrap();
        let mut bad = serde_json::from_str::<Address>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        bad.token = "wrong".into();
        assert_eq!(ask(&bad, &request("x"), Duration::from_secs(2)), None);
        assert!(hub.front().is_none());
        drop(server);
        assert!(!file.exists());
        assert_eq!(ask(&bad, &request("x"), Duration::from_secs(2)), None);
    }
}
