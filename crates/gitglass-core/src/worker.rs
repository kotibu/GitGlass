use super::*;
use gitglass_git::run;
use notify::{RecursiveMode, Watcher};
use std::sync::mpsc::*;
pub enum Event {
    Snapshot(String, Vec<Change>, Vec<Commit>),
    Log(Report, bool),
    Error(String),
    Done,
}
pub struct Worker {
    pub rx: Receiver<Event>,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<Vec<String>>>,
    cancel: tokio::sync::watch::Sender<u64>,
    _watch: Option<notify::RecommendedWatcher>,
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
        let mut watch = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            if let Ok(e) = e {
                if !e.kind.is_access()
                    && e.paths
                        .iter()
                        .any(|p| !p.components().any(|c| c.as_os_str() == "target"))
                {
                    let _ = d.try_send(());
                }
            }
        })
        .ok();
        if let Some(w) = &mut watch {
            if let Err(e) = w.watch(&root, RecursiveMode::Recursive) {
                let _ = send.send(Event::Error(e.to_string()));
            }
        }
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move{
while let Some(batch)=jobs.recv().await{
stop.borrow_and_update();
let work=async{
for args in batch{
let r=run(&root,args).await?;let ok=r.code==Some(0);let _=send.send(Event::Log(r,true));if !ok{break}
}
let r=run(&root,words("status --porcelain=v1 -z -b --ignored --untracked-files=normal")).await?;
let (branch,changes)=if r.code==Some(0){gitglass_git::status(&r.out)}else{(r.err.clone(),vec![])};
let ok=r.code==Some(0);let _=send.send(Event::Log(r,false));
let graph=if ok{let mut a=words("log --all --topo-order --decorate=short -n 50000");a.push(gitglass_graph::FORMAT.into());if !branch.starts_with("No commits yet"){a.push("HEAD".into())}
let r=run(&root,a).await?;let g=gitglass_graph::parse(&r.out);let _=send.send(Event::Log(r,false));g}else{vec![]};
let _=send.send(Event::Snapshot(branch,changes,graph));Ok::<_,gitglass_git::Error>(())
};
let result=tokio::select!{r=work=>r,_=stop.changed()=>Err(gitglass_git::Error::Cancelled)};
if let Err(e)=result{let _=send.send(Event::Error(e.to_string()));}
if send.send(Event::Done).is_err(){break}
}
})
        });
        Self {
            rx,
            tx,
            cancel,
            _watch: watch,
            dirty,
        }
    }
}
