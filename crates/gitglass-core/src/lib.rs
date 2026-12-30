mod preview;
pub use preview::{explain, preview};
mod worker;
pub use gitglass_config::{file, Settings};
pub use gitglass_git::{Change, Report};
pub use gitglass_graph::Commit;
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};
use worker::*;
pub fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}
pub fn draft(v: Vec<Vec<String>>) -> String {
    serde_json::to_string(&v).unwrap()
}
pub fn describe(r: &Report) -> String {
    format!(
        "{}  git {:?}\n{:?}   exit {:?}   {} ms\n{}\n{}",
        r.cwd,
        r.args,
        r.started,
        r.code,
        r.ms,
        r.out.replace('\0', " "),
        r.err
    )
}
pub struct Repo {
    pub files: Vec<String>,
    pub root: PathBuf,
    pub branch: String,
    pub changes: Vec<Change>,
    pub graph: Vec<Commit>,
    pub history: VecDeque<Report>,
    pub output: String,
    pub busy: bool,
    pub generation: u64,
    worker: Worker,
    changed: Option<Instant>,
}
impl Repo {
    pub fn discover(path: PathBuf) -> PathBuf {
        let mut root = path.canonicalize().unwrap_or(path);
        if let Some(dir) = root.ancestors().find(|p| p.join(".git").exists()) {
            root = dir.to_owned()
        }
        root
    }
    pub fn open(path: PathBuf) -> Self {
        let root = Self::discover(path);
        let worker = Worker::new(root.clone());
        worker.submit(vec![]);
        Self {
            root,
            files: vec![],
            worker,
            branch: String::new(),
            changes: vec![],
            graph: vec![],
            history: VecDeque::new(),
            output: String::new(),
            busy: true,
            generation: 0,
            changed: None,
        }
    }
    pub fn cancel(&self) {
        self.worker.cancel()
    }
    pub fn execute(&mut self, s: &str) -> Result<(), String> {
        let v: Vec<Vec<String>> = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if v.is_empty()
            || v.iter()
                .any(|a| a.is_empty() || a.iter().any(|x| x.contains(['\0', '�'])))
        {
            return Err("Expected [[\"status\"]] with valid UTF-8".into());
        }
        if self.busy {
            return Err("Busy".into());
        }
        self.busy = true;
        self.output.clear();
        self.worker.submit(v);
        Ok(())
    }
    pub fn refresh(&mut self) {
        if !self.busy {
            self.busy = true;
            self.worker.submit(vec![])
        }
    }
    pub fn poll(&mut self) {
        while let Ok(e) = self.worker.rx.try_recv() {
            match e {
                Event::Files(files) => self.files = files,
                Event::Done => self.busy = false,
                Event::Error(s) => self.output.push_str(&s),
                Event::Snapshot(b, c, g) => {
                    self.branch = b;
                    self.changes = c;
                    if let Some(g) = g {
                        self.graph = g
                    }
                    self.generation += 1;
                }
                Event::Log(r, user) => {
                    if user {
                        self.output += &describe(&r);
                        self.output.push('\n')
                    } else if r.code != Some(0) {
                        self.output += &r.err
                    }
                    self.history.push_front(r);
                    let mut bytes = 0;
                    self.history.truncate(
                        self.history
                            .iter()
                            .take(80)
                            .take_while(|r| {
                                bytes += r.out.len() + r.err.len();
                                bytes < 32_000_000
                            })
                            .count()
                            .max(1),
                    );
                }
            }
        }
        if self.worker.changed() {
            self.changed = Some(Instant::now())
        }
        if !self.busy
            && self
                .changed
                .is_some_and(|t| t.elapsed() > Duration::from_millis(450))
        {
            self.changed = None;
            self.refresh()
        }
    }
}
pub use gitglass_actions::{parse, Action};
pub const DEFAULT: &str = include_str!("../../../configs/actions.gul");
pub const ENV: &str =
    "git • GIT_OPTIONAL_LOCKS=0 GIT_TERMINAL_PROMPT=0 GIT_LITERAL_PATHSPECS=1 GIT_EDITOR=true";
pub fn config() -> String {
    std::fs::read_to_string(file("actions.gul")).unwrap_or_else(|_| DEFAULT.into())
}
impl Repo {
    pub fn enabled(&self, a: &Action) -> bool {
        a.enabled(
            self.changes
                .iter()
                .filter(|x| !x.xy.starts_with([' ', '?', '!', 'U']))
                .count(),
            self.changes.iter().filter(|x| x.xy != "!!").count(),
        )
    }
}
