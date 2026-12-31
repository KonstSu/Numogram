//! Maxima in the background: one process, one question at a time, stopped when nobody needs it.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const PRELUDE: &str = include_str!("prelude.mac");
const LIMIT: Duration = Duration::from_secs(20);
/// An idle Maxima leaves after this time; the next one starts in a few hundredths of a second.
const IDLE: Duration = Duration::from_secs(120);

pub type Answers = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Done {
        result: String,
        /// The value in numbers, where the app cannot find it on its own.
        #[serde(default)]
        approx: String,
        #[serde(default)]
        notes: Vec<String>,
        /// Questions of Maxima that were answered on the way.
        #[serde(default)]
        asked: Answers,
    },
    Ask(String),
    Failed(String),
}
struct Job {
    query: String,
    answers: Answers,
}
#[derive(Default)]
struct Shared {
    wanted: HashSet<String>,
    running: Option<String>,
    child: Option<Child>,
}
pub struct Maxima {
    jobs: mpsc::Sender<Job>,
    shared: Arc<Mutex<Shared>>,
}

pub fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NUMOGRAM_MAXIMA") {
        return Some(p.into()).filter(|p: &PathBuf| p.exists());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let known = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"].map(PathBuf::from);
    known.into_iter().chain(std::env::split_paths(&path)).map(|d| d.join("maxima")).find(|p| p.is_file())
}

impl Maxima {
    /// `tell` is called on the thread of the worker.
    pub fn new(folder: PathBuf, tell: impl Fn(String, Reply) + Send + 'static) -> Maxima {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mine = shared.clone();
        std::thread::spawn(move || {
            let mut worker = Worker { shared: mine, folder, io: None };
            loop {
                let job = match inbox.recv_timeout(IDLE) {
                    Ok(j) => j,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        worker.stop();
                        match inbox.recv() { Ok(j) => j, Err(_) => return }
                    }
                    Err(_) => return,
                };
                {
                    let mut s = worker.shared.lock().unwrap();
                    if !s.wanted.contains(&job.query) { continue }
                    s.running = Some(job.query.clone());
                }
                let mut reply = worker.work(&job);
                // Stopped for another text, but wanted again by now.
                if reply == Reply::Failed("Maxima stopped".into()) && worker.shared.lock().unwrap().wanted.contains(&job.query) {
                    reply = worker.work(&job);
                }
                let still = {
                    let mut s = worker.shared.lock().unwrap();
                    s.running = None;
                    s.wanted.contains(&job.query)
                };
                if still { tell(job.query, reply) }
            }
        });
        Maxima { jobs, shared }
    }
    /// What the sheet waits for now. A computation that nobody waits for is stopped.
    pub fn want(&self, wanted: HashSet<String>) {
        let mut s = self.shared.lock().unwrap();
        if s.running.as_ref().is_some_and(|r| !wanted.contains(r)) && let Some(c) = &mut s.child {
            let _ = c.kill();
        }
        s.wanted = wanted;
    }
    pub fn ask(&self, query: String, answers: Answers) {
        let _ = self.jobs.send(Job { query, answers });
    }
    /// Whether a process is there.
    pub fn awake(&self) -> bool {
        self.shared.lock().unwrap().child.is_some()
    }
    pub fn quit(&self) {
        if let Some(mut c) = self.shared.lock().unwrap().child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

struct Io {
    input: std::process::ChildStdin,
    output: mpsc::Receiver<Vec<u8>>,
}
struct Worker {
    shared: Arc<Mutex<Shared>>,
    folder: PathBuf,
    io: Option<Io>,
}
impl Worker {
    fn stop(&mut self) {
        self.io = None;
        if let Some(mut c) = self.shared.lock().unwrap().child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    fn start(&mut self) -> Result<(), String> {
        self.stop();
        let program = program().ok_or("This needs Maxima. In a terminal: brew install maxima")?;
        // A folder of its own, so that the user's maxima-init.mac changes nothing here.
        let mut c = Command::new(program)
            .arg("--very-quiet")
            .env("MAXIMA_USERDIR", &self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Maxima did not start: {e}"))?;
        let mut input = c.stdin.take().unwrap();
        let mut out = c.stdout.take().unwrap();
        let (tell, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0; 65536];
            while let Ok(n) = out.read(&mut b) {
                if n == 0 || tell.send(b[..n].to_vec()).is_err() { break }
            }
        });
        self.shared.lock().unwrap().child = Some(c);
        let one_line: String = PRELUDE.lines().filter(|l| !l.starts_with("/*")).collect::<Vec<_>>().join(" ");
        writeln!(input, "{one_line}").map_err(|e| e.to_string())?;
        self.io = Some(Io { input, output });
        Ok(())
    }
    fn work(&mut self, job: &Job) -> Reply {
        if self.io.is_none() && let Err(e) = self.start() { return Reply::Failed(e) }
        let line = format!(
            "(cc_r:errcatch({}),if cc_r=[] then print(\"<<BAD>>\") else (print(\"<<OK>>\"),print(string(cc_r[1])),cc_a:errcatch(cc_number(cc_r[1],{})),print(\"<<NUMBER>>\"),print(if cc_a=[] then \"\" else string(cc_a[1]))),print(\"<<END>>\"))$",
            job.query, job.query.contains("/10^")
        );
        if self.send(&line).is_err() {
            // It may have been stopped a moment ago.
            if let Err(e) = self.start().and_then(|_| self.send(&line)) { return Reply::Failed(e) }
        }
        let mut asked = Answers::new();
        let mut text = String::new();
        let mut bytes = vec![];
        let until = Instant::now() + LIMIT;
        loop {
            match self.io.as_ref().unwrap().output.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(b) => bytes.extend(b),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.stop();
                    return Reply::Failed(format!("Stopped: no result after {} s", LIMIT.as_secs()));
                }
                Err(_) => {
                    self.stop();
                    return Reply::Failed("Maxima stopped".into());
                }
            }
            if let Ok(t) = std::str::from_utf8(&bytes) {
                text += t;
                bytes.clear();
            }
            if text.contains("<<END>>") { return read(&text, asked) }
            if text.contains("encountered a Lisp error") {
                self.stop();
                return Reply::Failed("Maxima failed at this".into());
            }
            let t = text.trim_end();
            if t.ends_with('?') && let Some(i) = t.rfind("Is ") {
                let question = t[i..].split_whitespace().collect::<Vec<_>>().join(" ");
                match job.answers.get(&question) {
                    Some(a) if !asked.contains_key(&question) => {
                        if self.send(&format!("{a};")).is_err() { return Reply::Failed("Maxima stopped".into()) }
                        asked.insert(question, a.clone());
                        text.clear();
                    }
                    _ => {
                        // Leave no process waiting for an answer.
                        self.stop();
                        return Reply::Ask(question);
                    }
                }
            }
        }
    }
    fn send(&mut self, line: &str) -> Result<(), String> {
        let io = self.io.as_mut().ok_or("Maxima is not running")?;
        writeln!(io.input, "{line}").and_then(|_| io.input.flush()).map_err(|e| e.to_string())
    }
}

fn read(text: &str, asked: Answers) -> Reply {
    let between = |a: &str, b: &str| text.split_once(a).and_then(|(_, t)| t.split_once(b)).map(|(t, _)| t.trim().to_string());
    let Some(result) = between("<<OK>>", "<<NUMBER>>") else {
        let first = text.split("<<BAD>>").next().unwrap_or("");
        let lines: Vec<&str> = first.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("<<")).collect();
        let said = lines.first().map_or("Maxima could not do this".into(), |l| l.trim_end_matches('.').to_string());
        return Reply::Failed(friendly(&said));
    };
    let mut notes = vec![];
    if text.contains("Principal Value") { notes.push("Principal value: the integral itself diverges".into()) }
    if text.contains("solutions will be lost") { notes.push("There may be more solutions".into()) }
    Reply::Done { result, approx: between("<<NUMBER>>", "<<END>>").unwrap_or_default(), notes, asked }
}
fn friendly(s: &str) -> String {
    let l = s.to_lowercase();
    if l.contains("divergent") {
        "The integral diverges".into()
    } else if l.contains("0 to a negative") || l.contains("division by") {
        "Division by zero".into()
    } else if let Some(t) = s.strip_prefix("CC: ") {
        t.into()
    } else {
        crate::expr::decode(&s.replace("v_", ""))
    }
}

/// What can be answered to a question.
pub fn choices(question: &str) -> &'static [&'static str] {
    if question == crate::julia::SET_UP {
        &["set up"]
    } else if question.contains("positive, negative or zero") {
        &["positive", "negative", "zero"]
    } else if question.contains("positive or negative") {
        &["positive", "negative"]
    } else if question.contains("zero or nonzero") {
        &["zero", "nonzero"]
    } else {
        &["yes", "no"]
    }
}
/// `Is v_a positive, negative or zero?` and `positive` as `a positive`.
pub fn assumption(question: &str, answer: &str) -> String {
    let q = readable(question);
    let q = q.trim_start_matches("Is ").trim_end_matches('?');
    match answer {
        "yes" => q.into(),
        "no" => format!("not: {q}"),
        a => {
            let i = [" positive", " zero"].iter().filter_map(|w| q.find(w)).min().unwrap_or(q.len());
            format!("{} {a}", &q[..i])
        }
    }
}
pub fn readable(question: &str) -> String {
    crate::expr::decode(&question.replace("v_", "").replace("%pi", "π").replace('*', "·"))
}
