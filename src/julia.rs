//! Julia in the background, for systems that the solver inside does not manage. Started when one appears, stopped when idle.
use std::{
    collections::HashSet,
    io::{BufReader, BufRead, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const SERVE: &str = include_str!("serve.jl");
const SOLVER: &str = "OrdinaryDiffEqRosenbrock";
/// Starting takes seconds, so an idle Julia stays longer than Maxima.
const IDLE: Duration = Duration::from_secs(300);
const LIMIT: Duration = Duration::from_secs(60);
/// A result that nobody waits for any more is often there soon; stopping Julia costs more.
const PATIENCE: Duration = Duration::from_secs(4);
/// The question of a diagram, and its only answer
pub const SET_UP: &str = "set up Julia";

/// A system for Julia. The code is the same for other values of its numbers, so it is compiled once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Task(pub String);
impl Task {
    pub fn new(span: (f64, f64), numbers: &[f64], start: &[f64], code: &str) -> Task {
        let row = |v: &[f64]| v.iter().map(|v| if v.is_nan() { "NaN".into() } else if v.is_infinite() { if *v > 0.0 { "Inf".into() } else { "-Inf".into() } } else { format!("{v:e}") }).collect::<Vec<String>>().join(" ");
        Task(format!("{}\n{}\n{}\n{code}\n", row(&[span.0, span.1]), row(numbers), row(start)))
    }
    fn states(&self) -> usize { self.0.lines().nth(2).unwrap_or("").split(' ').count() }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    pub t: Vec<f64>,
    /// States and their rates, one time after the other
    pub x: Vec<f64>,
    pub f: Vec<f64>,
}
pub type Reply = Result<Course, String>;
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Missing,
    /// Julia is there, its solver is not chosen yet
    Bare,
    SettingUp,
    Failed(String),
    Ready,
}

fn program() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let known = [home.join(".juliaup/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    let path = std::env::var_os("PATH").unwrap_or_default();
    known.into_iter().chain(std::env::split_paths(&path)).map(|d| d.join("julia")).find(|p| p.is_file())
}
/// The program itself, without the launcher that chooses a version: it can be stopped, and starts sooner.
fn prepared(folder: &Path) -> Option<PathBuf> {
    let p = PathBuf::from(std::fs::read_to_string(folder.join("ready")).ok()?.trim());
    (p.is_file() && folder.join("env/Manifest.toml").is_file()).then_some(p)
}
pub fn state(folder: &Path) -> State {
    if prepared(folder).is_some() { State::Ready } else if program().is_some() { State::Bare } else { State::Missing }
}
/// An environment of its own: that of the user stays as it is. Takes what is on the disk already, else loads it.
pub fn set_up(folder: &Path) -> Result<(), String> {
    let julia = program().ok_or("Julia is not installed")?;
    let env = folder.join("env");
    std::fs::create_dir_all(&env).map_err(|e| e.to_string())?;
    let run = |code: &str, offline: bool| -> Result<String, String> {
        let o = Command::new(&julia).args(["--startup-file=no", "--project"]).arg("-e").arg(code)
            .env("JULIA_PROJECT", &env).env("JULIA_PKG_OFFLINE", offline.to_string()).env("JULIA_NUM_PRECOMPILE_TASKS", "4")
            .stdin(Stdio::null()).current_dir(&env).output().map_err(|e| e.to_string())?;
        if o.status.success() { return Ok(String::from_utf8_lossy(&o.stdout).trim().into()) }
        let e = String::from_utf8_lossy(&o.stderr).lines().find(|l| l.starts_with("ERROR")).unwrap_or("ERROR: it stopped").to_string();
        Err(format!("Julia's solver could not be set up: {}", e.trim_start_matches("ERROR: ")))
    };
    let add = format!("using Pkg; Pkg.activate(\".\"); Pkg.add(\"{SOLVER}\"); using {SOLVER}");
    run(&add, true).or_else(|_| run(&add, false))?;
    let real = run("print(joinpath(Sys.BINDIR, Base.julia_exename()))", true)?;
    std::fs::write(folder.join("ready"), real).map_err(|e| e.to_string())
}

#[derive(Default)]
struct Shared {
    wanted: HashSet<Task>,
    running: Option<(Task, Instant)>,
    child: Option<Child>,
}
pub struct Julia {
    tasks: mpsc::Sender<Task>,
    shared: Arc<Mutex<Shared>>,
}
impl Julia {
    /// `tell` is called on the thread of the worker.
    pub fn new(folder: PathBuf, tell: impl Fn(Task, Reply) + Send + 'static) -> Julia {
        let (tasks, inbox) = mpsc::channel::<Task>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut worker = Worker { shared: shared.clone(), folder, io: None };
        std::thread::spawn(move || loop {
            let task = match inbox.recv_timeout(IDLE) {
                Ok(t) => t,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    worker.stop();
                    match inbox.recv() { Ok(t) => t, Err(_) => return }
                }
                Err(_) => return,
            };
            if !worker.shared.lock().unwrap().wanted.contains(&task) { continue }
            let mut reply = worker.work(&task);
            // Stopped for another text, but wanted again by now
            if reply.is_none() && worker.shared.lock().unwrap().wanted.contains(&task) { reply = worker.work(&task) }
            worker.shared.lock().unwrap().running = None;
            tell(task, reply.unwrap_or(Err("Julia stopped".into())));
        });
        Julia { tasks, shared }
    }
    /// What the sheet waits for now.
    pub fn want(&self, wanted: HashSet<Task>) {
        let mut s = self.shared.lock().unwrap();
        if s.running.as_ref().is_some_and(|(t, since)| !wanted.contains(t) && since.elapsed() > PATIENCE) && let Some(c) = &mut s.child { let _ = c.kill(); }
        s.wanted = wanted;
    }
    pub fn ask(&self, task: Task) { let _ = self.tasks.send(task); }
    pub fn awake(&self) -> bool { self.shared.lock().unwrap().child.is_some() }
    pub fn quit(&self) {
        if let Some(mut c) = self.shared.lock().unwrap().child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
struct Io {
    input: std::process::ChildStdin,
    output: mpsc::Receiver<Reply>,
    /// How many states the next answer has
    states: mpsc::Sender<usize>,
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
        let program = prepared(&self.folder).ok_or("Julia is not set up")?;
        let serve = self.folder.join("serve.jl");
        std::fs::write(&serve, SERVE).map_err(|e| e.to_string())?;
        let mut c = Command::new(program).args(["--startup-file=no", "--threads=1"]).arg(&serve)
            .env("JULIA_PROJECT", self.folder.join("env")).env("JULIA_PKG_OFFLINE", "true")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|e| format!("Julia did not start: {e}"))?;
        let input = c.stdin.take().unwrap();
        let mut out = BufReader::new(c.stdout.take().unwrap());
        let (tell, output) = mpsc::channel();
        let (states, next) = mpsc::channel::<usize>();
        std::thread::spawn(move || while let Ok(n) = next.recv() {
            let Some(reply) = read(&mut out, n) else { return };
            if tell.send(reply).is_err() { return }
        });
        self.shared.lock().unwrap().child = Some(c);
        self.io = Some(Io { input, output, states });
        Ok(())
    }
    /// Nothing if the process ended.
    fn work(&mut self, task: &Task) -> Option<Reply> {
        if self.io.is_none() && let Err(e) = self.start() { return Some(Err(e)) }
        self.shared.lock().unwrap().running = Some((task.clone(), Instant::now()));
        let io = self.io.as_mut().unwrap();
        let sent = io.input.write_all(task.0.as_bytes()).and_then(|_| io.input.flush()).is_ok() && io.states.send(task.states()).is_ok();
        let reply = if sent { io.output.recv_timeout(LIMIT) } else { Err(mpsc::RecvTimeoutError::Disconnected) };
        match reply {
            Ok(r) => Some(r),
            Err(e) => {
                self.stop();
                (e == mpsc::RecvTimeoutError::Timeout).then(|| Err(format!("Stopped: no result from Julia after {} s", LIMIT.as_secs())))
            }
        }
    }
}
fn read(out: &mut impl BufRead, states: usize) -> Option<Reply> {
    loop {
        let mut line = vec![];
        if out.read_until(b'\n', &mut line).ok()? == 0 { return None }
        let line = String::from_utf8_lossy(&line);
        if let Some(e) = line.strip_prefix("<<BAD>> ") { return Some(Err(e.trim().chars().take(110).collect())) }
        let Some(k) = line.strip_prefix("<<RUN>> ") else { continue };
        let k: usize = k.trim().parse().ok()?;
        let mut row = |n: usize| -> Option<Vec<f64>> {
            let mut b = vec![0; n * 8];
            out.read_exact(&mut b).ok()?;
            Some(b.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect())
        };
        return Some(Ok(Course { t: row(k)?, x: row(k * states)?, f: row(k * states)? }));
    }
}
