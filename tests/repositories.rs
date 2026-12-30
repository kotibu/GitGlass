use gitglass_core::*;
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
fn git(p: &Path, args: &[&str]) {
    let r = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&r.stderr)
    );
}
fn init() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-b", "main"]);
    git(d.path(), &["config", "user.name", "Test"]);
    git(d.path(), &["config", "user.email", "test@example.org"]);
    d
}
fn wait(r: &mut Repo) {
    let start = Instant::now();
    while r.busy {
        r.poll();
        assert!(start.elapsed() < Duration::from_secs(10), "{}", r.output);
        std::thread::sleep(Duration::from_millis(10))
    }
}
#[test]
fn literal_path_commit_and_unborn_head() {
    let d = init();
    let mut r = Repo::open(d.path().into());
    wait(&mut r);
    assert!(r.graph.is_empty());
    let name = "--a $b [1] ю.txt";
    std::fs::write(d.path().join(name), "test").unwrap();
    r.refresh();
    wait(&mut r);
    assert_eq!(r.changes[0].path, name);
    let actions = parse(DEFAULT).unwrap();
    let add = actions.iter().find(|a| a.id == "Stage").unwrap();
    r.execute(&draft(add.expand(name, "").unwrap())).unwrap();
    wait(&mut r);
    assert_eq!(r.changes[0].xy, "A ");
    let mut a = actions.iter().find(|a| a.id == "commit").unwrap().clone();
    assert!(r.enabled(&a));
    a.fields[0].value = "hello ${hash} $x ; echo 123".into();
    r.execute(&draft(a.expand("", "test").unwrap())).unwrap();
    wait(&mut r);
    assert_eq!(r.graph[0].title, a.fields[0].value);
    assert!(r.changes.is_empty());
}
#[test]
fn merge_and_detached_head() {
    let d = init();
    let p = d.path();
    for args in [
        "commit --allow-empty -m base",
        "switch -c topic",
        "commit --allow-empty -m topic",
        "switch main",
        "commit --allow-empty -m main",
        "merge --no-ff topic -m joined",
        "tag v1",
        "checkout --detach HEAD~1",
    ] {
        git(p, &args.split_whitespace().collect::<Vec<_>>())
    }
    let mut r = Repo::open(p.into());
    wait(&mut r);
    assert_eq!(r.graph.len(), 4);
    let merge = r.graph.iter().find(|c| c.title == "joined").unwrap();
    assert_eq!(merge.edges.len(), 2);
    assert!(merge.refs.contains("v1"));
    assert!(r.graph.iter().any(|c| c.refs.contains("HEAD")));
}
#[test]
fn failure_stops_batch() {
    let d = init();
    let mut r = Repo::open(d.path().into());
    wait(&mut r);
    r.execute(r#"[["rev-parse","--verify","missing"],["commit","--allow-empty","-m","wrong"]]"#)
        .unwrap();
    wait(&mut r);
    assert!(r.graph.is_empty());
    assert!(r.output.contains("missing"));
    assert!(!r.output.contains("wrong"));
}
#[test]
fn gul_validation() {
    assert!(parse(r#"button "bad"{command=["sh","-c","true"]}"#).is_err());
    assert!(parse(r#"button "bad"{enabled_when="exec()" command=["git","status"]}"#).is_err());
    assert!(parse(r#"button "bad"{command=["git","${unknown}"]}"#).is_err());
    let a=parse(r#"button "a"{pre{run ["git","status"]} input "x"{type="select" options=["a","b"]} command=["git","show","${x}"] post{run ["git","log"]}}"#).unwrap();
    assert_eq!(a[0].expand("", "").unwrap()[1], ["show", "a"]);
}
#[test]
fn external_changes_and_index() {
    let d = init();
    let mut r = Repo::open(d.path().into());
    wait(&mut r);
    std::fs::create_dir(d.path().join("nested")).unwrap();
    std::fs::write(d.path().join("nested/example.txt"), "hi").unwrap();
    let now = Instant::now();
    while !r.files.iter().any(|s| s == "nested/example.txt") {
        r.poll();
        assert!(now.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(20))
    }
}
#[test]
fn conflict_and_resolution() {
    let d = init();
    let p = d.path();
    let commit = |s: &str| {
        std::fs::write(p.join("file"), s).unwrap();
        git(p, &["add", "file"]);
        git(p, &["commit", "-m", s])
    };
    commit("base");
    git(p, &["switch", "-c", "topic"]);
    commit("topic");
    git(p, &["switch", "main"]);
    commit("main");
    let mut r = Repo::open(p.into());
    wait(&mut r);
    r.execute(r#"[["merge","topic"]]"#).unwrap();
    wait(&mut r);
    assert_eq!(r.changes[0].xy, "UU");
    r.execute(
        r#"[["checkout","--theirs","--","file"],["add","--","file"],["commit","--no-edit"]]"#,
    )
    .unwrap();
    wait(&mut r);
    assert_eq!(r.graph[0].parents.split_whitespace().count(), 2);
    assert!(r.changes.is_empty());
    assert_eq!(std::fs::read_to_string(p.join("file")).unwrap(), "topic");
}
#[test]
fn linked_worktree() {
    let d = init();
    let other = tempfile::tempdir().unwrap();
    let target = other.path().join("tree");
    git(d.path(), &["commit", "--allow-empty", "-m", "base"]);
    git(
        d.path(),
        &["worktree", "add", "-b", "other", target.to_str().unwrap()],
    );
    let mut r = Repo::open(target);
    wait(&mut r);
    assert!(r.branch.starts_with("other"));
    assert_eq!(r.graph.len(), 1);
}
