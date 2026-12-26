//! Voice typing through the Doubao input method on Windows.
//!
//! Doubao ignores simulated shortcuts: Windows marks them, and no program can take the mark off. The microphone button on
//! its toolbar works though, even while the toolbar is hidden. Doubao runs elevated, so Windows only accepts clicks from
//! an elevated program. That one step lives in a small helper process (`vibe-remote-voice`). It connects back to us,
//! knows only "start" and "stop", and exits with the connection.
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
pub mod doubao;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperState {
    #[default]
    Off,
    Starting,
    Ready,
    /// The permission prompt was declined, or the helper did not come up.
    Denied,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VoiceEvent {
    Started,
    Stopped,
    Failed { message: String },
}

type OnEvent = Arc<dyn Fn(Option<VoiceEvent>) + Send + Sync>;

#[derive(Default)]
struct Inner {
    state: HelperState,
    stream: Option<TcpStream>,
    closed: bool,
}

#[derive(Clone)]
pub struct Helper {
    inner: Arc<Mutex<Inner>>,
    on_event: OnEvent,
}

impl Helper {
    /// `on_event` gets helper events, and `None` when only the state changed.
    pub fn new(on_event: impl Fn(Option<VoiceEvent>) + Send + Sync + 'static) -> Self {
        Self { inner: Default::default(), on_event: Arc::new(on_event) }
    }

    pub fn state(&self) -> HelperState {
        self.inner.lock().unwrap().state
    }

    /// Returns false if the helper is not there to take the command.
    pub fn send(&self, start: bool) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let line: &[u8] = if start { b"start\n" } else { b"stop\n" };
        inner.stream.as_mut().is_some_and(|s| s.write_all(line).is_ok())
    }

    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.closed = true;
        if let Some(s) = inner.stream.take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    /// Starts the helper in the background; Windows asks for permission.
    pub fn launch(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.closed || matches!(inner.state, HelperState::Starting | HelperState::Ready) {
                return;
            }
            inner.state = HelperState::Starting;
        }
        (self.on_event)(None);
        let this = self.clone();
        std::thread::spawn(move || {
            let result = this.connect(spawn_elevated);
            this.serve(result);
        });
    }

    fn connect(&self, spawn: impl FnOnce(u16, &str) -> Result<(), String>) -> Result<BufReader<TcpStream>, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let token = crate::bridge::random_token();
        spawn(listener.local_addr().map_err(|e| e.to_string())?.port(), &token)?;
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let Ok((stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_nodelay(true);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() && line.trim() == token {
                let _ = reader.get_ref().set_read_timeout(None);
                return Ok(reader);
            }
        }
        Err("语音组件没有启动成功".into())
    }

    fn serve(&self, connection: Result<BufReader<TcpStream>, String>) {
        let reader = connection.and_then(|r| {
            let stream = r.get_ref().try_clone().map_err(|e| e.to_string())?;
            let mut inner = self.inner.lock().unwrap();
            if inner.closed {
                let _ = stream.shutdown(Shutdown::Both);
            }
            inner.stream = Some(stream);
            inner.state = HelperState::Ready;
            Ok(r)
        });
        match reader {
            Err(message) => {
                self.inner.lock().unwrap().state = HelperState::Denied;
                (self.on_event)(Some(VoiceEvent::Failed { message }));
            }
            Ok(reader) => {
                (self.on_event)(None);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(event) = serde_json::from_str(&line) {
                        (self.on_event)(Some(event));
                    }
                }
                let mut inner = self.inner.lock().unwrap();
                inner.stream = None;
                inner.state = HelperState::Off;
                drop(inner);
                (self.on_event)(Some(VoiceEvent::Stopped));
            }
        }
    }
}

/// Whether there is a Doubao toolbar, which carries the microphone button. It does not have to be on screen.
pub fn toolbar_found() -> bool {
    #[cfg(windows)]
    return doubao::toolbar().is_some();
    #[cfg(not(windows))]
    false
}

#[cfg(not(windows))]
fn spawn_elevated(_: u16, _: &str) -> Result<(), String> {
    Err("豆包工具栏语音只支持 Windows".into())
}

#[cfg(windows)]
fn spawn_elevated(port: u16, token: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::{Shell::*, WindowsAndMessaging::SW_HIDE};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("vibe-remote-voice.exe");
    if !exe.exists() {
        return Err(format!("找不到语音组件：{}", exe.display()));
    }
    let (file, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("{port} {token}")));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| match e.code().0 as u32 {
        0x8007_04C7 => "没有允许语音组件运行，语音暂时不可用".to_string(),
        _ => format!("启动语音组件失败：{}", e.message()),
    })
}

/// The helper's main loop. `stop` also runs on the way out, so a recording never outlives the app. It has to cope
/// with being called when there is nothing to stop.
pub fn helper_loop(
    port: u16,
    token: &str,
    mut start: impl FnMut() -> VoiceEvent,
    mut stop: impl FnMut() -> VoiceEvent,
) -> std::io::Result<()> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    stream.set_nodelay(true)?;
    writeln!(stream, "{token}")?;
    let reader = BufReader::new(stream.try_clone()?);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in reader.lines().map_while(Result::ok) {
            let _ = tx.send(line == "start");
        }
    });
    // Ends when the app closes the connection.
    while let Ok(mut talk) = rx.recv() {
        // Starting and stopping take a moment. After quick presses only the last one still counts.
        while let Ok(newer) = rx.try_recv() {
            talk = newer;
        }
        let event = if talk { start() } else { stop() };
        // Even if the app is gone by now, the loop has to end normally and stop the recording.
        if writeln!(stream, "{}", serde_json::to_string(&event)?).is_err() {
            break;
        }
    }
    stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    use std::sync::mpsc;

    #[test]
    fn helper_talks_and_stops_when_the_app_goes_away() {
        let (tx, rx) = mpsc::channel();
        let helper = Helper::new(move |e| {
            let _ = tx.send(e);
        });
        let stops = Arc::new(AtomicU32::new(0));
        let counter = stops.clone();
        let reader = helper.connect(|port, token| {
            let token = token.to_string();
            std::thread::spawn(move || {
                // A stranger without the token must not be taken for the helper.
                let mut bad = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
                let _ = writeln!(bad, "wrong");
                helper_loop(
                    port,
                    &token,
                    || VoiceEvent::Started,
                    || {
                        counter.fetch_add(1, SeqCst);
                        VoiceEvent::Stopped
                    },
                )
            });
            Ok(())
        });
        let this = helper.clone();
        let serving = std::thread::spawn(move || this.serve(reader));
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), None);
        assert_eq!(helper.state(), HelperState::Ready);
        assert!(helper.send(true));
        assert_eq!(next(), Some(VoiceEvent::Started));
        assert!(helper.send(false));
        assert_eq!(next(), Some(VoiceEvent::Stopped));
        assert!(helper.send(true));
        assert_eq!(next(), Some(VoiceEvent::Started));
        helper.close();
        serving.join().unwrap();
        let t = Instant::now();
        while stops.load(SeqCst) < 2 && t.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(stops.load(SeqCst), 2);
        assert!(!helper.send(true));
    }

    #[test]
    fn quick_presses_end_with_the_last_one() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(vec![]));
        let (a, b) = (log.clone(), log.clone());
        let helper = std::thread::spawn(move || {
            let slow = |log: &Mutex<Vec<&str>>, what| {
                log.lock().unwrap().push(what);
                std::thread::sleep(Duration::from_millis(150));
            };
            helper_loop(
                port,
                "t",
                move || {
                    slow(&a, "start");
                    VoiceEvent::Started
                },
                move || {
                    slow(&b, "stop");
                    VoiceEvent::Stopped
                },
            )
        });
        let (mut s, _) = listener.accept().unwrap();
        s.write_all(b"start\n").unwrap();
        std::thread::sleep(Duration::from_millis(60));
        s.write_all(b"stop\nstart\nstop\nstart\nstop\n").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(*log.lock().unwrap(), ["start", "stop"]);
        drop(s);
        helper.join().unwrap().unwrap();
    }

    #[test]
    fn declined_prompt_is_reported() {
        let (tx, rx) = mpsc::channel();
        let helper = Helper::new(move |e| {
            let _ = tx.send(e);
        });
        let result = helper.connect(|_, _| Err("no".into()));
        helper.serve(result);
        assert_eq!(rx.recv().unwrap(), Some(VoiceEvent::Failed { message: "no".into() }));
        assert_eq!(helper.state(), HelperState::Denied);
    }
}
