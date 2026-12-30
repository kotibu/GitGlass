pub fn preview(json: &str) -> String {
    match serde_json::from_str::<Vec<Vec<String>>>(json) {
        Ok(commands) => explain(&commands),
        Err(e) => e.to_string(),
    }
}
pub fn explain(commands: &[Vec<String>]) -> String {
    commands
        .iter()
        .map(|args| {
            let operation = args.first().map_or("", String::as_str);
            let description = match operation {
                "add" => "Update the index with working tree content.",
                "restore" if args.iter().any(|a| a == "--staged") => {
                    "Replace staged entries from HEAD."
                }
                "commit" if args.iter().any(|a| a == "--amend") => {
                    "Replace the current commit with a new one."
                }
                "commit" => "Record staged changes on the current HEAD.",
                "pull" => "Fetch and integrate upstream changes into the current branch.",
                "fetch" => "Download objects and update remote-tracking refs.",
                "push" => "Publish local refs and objects to a remote.",
                "switch" | "checkout" | "restore" => {
                    "Change HEAD or replace files. Local edits may be lost."
                }
                "rebase" => "Replay commits or change an ongoing rebase. Commit hashes may change.",
                "merge" | "cherry-pick" => {
                    "Integrate commits. May change the index, create commits or leave conflicts."
                }
                "stash" => "Inspect, save or reapply local changes. May modify the working tree.",
                "status" | "diff" | "show" | "blame" | "log" => {
                    "Inspect repository state or content."
                }
                "clone" | "init" => "Create or initialize a repository on disk.",
                _ => "Check options for changes to files, configuration or refs.",
            };
            let args = args
                .iter()
                .map(|s| {
                    if !s.is_empty()
                        && s.chars()
                            .all(|c| c.is_alphanumeric() || "-_./:@".contains(c))
                    {
                        s.clone()
                    } else {
                        format!("{s:?}")
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!("git {args}\n{description}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
