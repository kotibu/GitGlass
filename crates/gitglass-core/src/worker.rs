use super::*;
use gitglass_git::run;
use notify::{RecursiveMode, Watcher};
use std::sync::mpsc::*;
pub enum Event {
    Snapshot(String, Vec<Change>, Option<Vec<Commit>>),
    Log(Report, bool),
    Error(String),
    Files(Vec<String>),
    Done,
}
pub struct Worker {
    pub rx: Receiver<Event>,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<Vec<String>>>,
    cancel: tokio::sync::watch::Sender<u64>,

    dirty: Receiver<()>,
}
impl Worker {
    pub fn submit(&self, v: Vec<Vec<String>>) {
        let _ = self.tx.send(v);
    }
    pub fn cancel(&self) {
        self.cancel.send_modify(|x| *x += 1)
    }
    pub fn changed(&self) -> bool {
        self.dirty.try_recv().is_ok()
    }
    pub fn new(root: PathBuf) -> Self {
        let (send, rx) = channel();
        let (tx, mut jobs) = tokio::sync::mpsc::unbounded_channel::<Vec<Vec<String>>>();
        let (cancel, mut stop) = tokio::sync::watch::channel(0);
        let (d, dirty) = sync_channel(1);
        std::thread::spawn(move || {
            let _watch = observe(&root, d, &send);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let mut fingerprint = String::new();
                while let Some(batch) = jobs.recv().await {
                    let result = tokio::select! {
                        r=execute(&root,batch,&send,&mut fingerprint)=>r,
                        _=stop.changed()=>Err(gitglass_git::Error::Cancelled)
                    };
                    if let Err(e) = result {
                        let _ = send.send(Event::Error(e.to_string()));
                    }
                    if send.send(Event::Done).is_err() {
                        break;
                    }
                    stop.borrow_and_update();
                }
            });
        });
        Self {
            rx,
            tx,
            cancel,
            dirty,
        }
    }
}
fn observe(
    root: &std::path::Path,
    d: SyncSender<()>,
    send: &Sender<Event>,
) -> Option<notify::RecommendedWatcher> {
    let watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if let Ok(e) = e {
            if !e.kind.is_access()
                && e.paths
                    .iter()
                    .any(|p| !p.components().any(|c| c.as_os_str() == "target"))
            {
                let _ = d.try_send(());
            }
        }
    });
    let mut watch = match watcher {
        Ok(w) => w,
        Err(e) => {
            let _ = send.send(Event::Error(e.to_string()));
            return None;
        }
    };
    if let Err(e) = watch.watch(root, RecursiveMode::Recursive) {
        let _ = send.send(Event::Error(e.to_string()));
    }
    if let Ok(s) = std::fs::read_to_string(root.join(".git")) {
        if let Some(p) = s.trim().strip_prefix("gitdir: ") {
            let path = root.join(p);
            let _ = watch.watch(&path, RecursiveMode::Recursive);
            if let Ok(common) = std::fs::read_to_string(path.join("commondir")) {
                let _ = watch.watch(
                    &path.join(common.trim()).join("refs"),
                    RecursiveMode::Recursive,
                );
            }
        }
    }
    Some(watch)
}
async fn execute(
    root: &std::path::Path,
    batch: Vec<Vec<String>>,
    send: &Sender<Event>,
    fingerprint: &mut String,
) -> Result<(), gitglass_git::Error> {
    for args in batch {
        let r = run(root, args).await?;
        let ok = r.code == Some(0);
        let _ = send.send(Event::Log(r, true));
        if !ok {
            break;
        }
    }
    let r = run(
        root,
        words("status --porcelain=v1 -z -b --ignored --untracked-files=normal"),
    )
    .await?;
    let ok = r.code == Some(0);
    let (branch, changes) = if ok {
        gitglass_git::status(&r.out)
    } else {
        (r.err.clone(), vec![])
    };
    let _ = send.send(Event::Log(r, false));
    if ok {
        let r = run(
            root,
            words("ls-files -z --cached --others --exclude-standard --deduplicate"),
        )
        .await?;
        let files = r.out.split_terminator('\0').map(String::from).collect();
        let _ = send.send(Event::Files(files));
        let _ = send.send(Event::Log(r, false));
    }
    let graph = if ok {
        let refs = run(
            root,
            words("for-each-ref --format=%(objectname):%(refname):%(symref)"),
        )
        .await?;
        let key = format!("{branch}\0{}", refs.out);
        let reusable = refs.code == Some(0) && !branch.starts_with("HEAD ") && key == *fingerprint;
        let _ = send.send(Event::Log(refs, false));
        if reusable {
            None
        } else {
            let mut args = words("log --all --topo-order --decorate=short -n 50000");
            args.push(gitglass_graph::FORMAT.into());
            let r = run(root, args).await?;
            let g = gitglass_graph::parse(&r.out);
            if r.code == Some(0) {
                *fingerprint = key
            } else {
                fingerprint.clear()
            }
            let _ = send.send(Event::Log(r, false));
            Some(g)
        }
    } else {
        fingerprint.clear();
        Some(vec![])
    };
    let _ = send.send(Event::Snapshot(branch, changes, graph));
    Ok(())
}
