use std::{
    path::Path,
    time::{Instant, SystemTime},
};
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("git: {0}")]
    Io(#[from] std::io::Error),
    #[error("Cancelled")]
    Cancelled,
}
#[derive(Debug)]
pub struct Report {
    pub args: Vec<String>,
    pub cwd: String,
    pub started: SystemTime,
    pub ms: u128,
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}
pub async fn run(path: &Path, args: Vec<String>) -> Result<Report, Error> {
    let started = SystemTime::now();
    let now = Instant::now();
    tracing::info!(cwd=?path,"starting git");
    let o = tokio::process::Command::new("git")
        .args(&args)
        .current_dir(path)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_EDITOR", "true")
        .kill_on_drop(true)
        .output()
        .await?;
    Ok(Report {
        args,
        cwd: path.display().to_string(),
        started,
        ms: now.elapsed().as_millis(),
        code: o.status.code(),
        out: String::from_utf8_lossy(&o.stdout).into(),
        err: String::from_utf8_lossy(&o.stderr).into(),
    })
}
#[derive(Debug)]
pub struct Change {
    pub xy: String,
    pub path: String,
}
pub fn status(s: &str) -> (String, Vec<Change>) {
    let mut lines = s.split('\0');
    let branch = lines
        .next()
        .unwrap_or_default()
        .trim_start_matches("## ")
        .to_owned();
    let mut changes = vec![];
    while let Some(line) = lines.next() {
        if let Some(path) = line.get(3..) {
            let xy = &line[..2];
            if xy.contains(['R', 'C']) {
                lines.next();
            }
            changes.push(Change {
                xy: xy.into(),
                path: path.into(),
            });
        }
    }
    (branch, changes)
}
