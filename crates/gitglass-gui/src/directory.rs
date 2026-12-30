use std::{
    path::PathBuf,
    sync::{mpsc, Arc},
};
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
    pub repository: bool,
}
pub enum Directory {
    Loading(mpsc::Receiver<std::io::Result<Arc<[Entry]>>>),
    Ready(Arc<[Entry]>),
    Failed(String),
}
impl Directory {
    pub fn load(dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = std::fs::read_dir(dir).map(|files| {
                let mut entries: Vec<_> = files
                    .flatten()
                    .filter(|e| e.file_name() != ".git")
                    .map(|e| {
                        let path = e.path();
                        let directory = e.file_type().is_ok_and(|t| t.is_dir());
                        let repository = directory && path.join(".git").exists();
                        Entry {
                            path,
                            directory,
                            repository,
                        }
                    })
                    .collect();
                entries.sort_by(|a, b| b.directory.cmp(&a.directory).then(a.path.cmp(&b.path)));
                entries.into()
            });
            let _ = tx.send(result);
        });
        Self::Loading(rx)
    }
    pub fn poll(&mut self) {
        if let Self::Loading(rx) = self {
            if let Ok(result) = rx.try_recv() {
                *self = match result {
                    Ok(entries) => Self::Ready(entries),
                    Err(e) => Self::Failed(e.to_string()),
                }
            }
        }
    }
}
