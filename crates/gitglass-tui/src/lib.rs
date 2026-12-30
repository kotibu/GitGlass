use crossterm::event::{self, Event, KeyCode as K, KeyEventKind};
use gitglass_core::*;
use ratatui::{prelude::*, widgets::*};
use std::{io, path::PathBuf, time::Duration};
pub fn run(root: PathBuf) -> io::Result<()> {
    let mut term = ratatui::init();
    let result = session(&mut term, Repo::open(root));
    ratatui::restore();
    result
}
fn session(term: &mut ratatui::DefaultTerminal, mut repo: Repo) -> io::Result<()> {
    let mut source = config();
    let mut check = std::time::Instant::now();
    let settings = Settings::load();
    let mut actions = parse(&source).unwrap_or_else(|_| parse(DEFAULT).unwrap());
    let mut page = 0;
    let mut pos = [0usize; 5];
    let mut path = String::new();
    let mut hash = String::new();
    let mut edit = None::<String>;
    let mut field = None::<(Action, usize)>;
    let mut scroll = 0u16;
    let mut dir = repo.root.clone();
    let mut files = list(&dir);
    let mut notice = String::new();
    loop {
        if check.elapsed() > Duration::from_secs(1) {
            check = std::time::Instant::now();
            let next = config();
            if next != source {
                source = next;
                match parse(&source) {
                    Ok(a) => actions = a,
                    Err(e) => notice = e,
                }
            }
        }
        let gen = repo.generation;
        repo.poll();
        if repo.generation != gen {
            files = list(&dir)
        }
        let count = [
            repo.graph.len(),
            repo.changes.len(),
            files.len(),
            actions.len(),
            repo.history.len(),
        ][page];
        pos[page] = pos[page].min(count.saturating_sub(1));
        let idx = pos[page];
        if page == 0 {
            if let Some(c) = repo.graph.get(idx) {
                hash = c.hash.clone()
            }
        }
        if page == 1 {
            if let Some(c) = repo.changes.get(idx) {
                path = c.path.clone()
            }
        }
        if page == 2 {
            if let Some(p) = files.get(idx) {
                path = p
                    .strip_prefix(&repo.root)
                    .unwrap_or(p)
                    .display()
                    .to_string()
            }
        }
        let title = if let Some((a, i)) = &field {
            format!(
                "{} / {}  {:?}",
                a.label, a.fields[*i].name, a.fields[*i].options
            )
        } else if edit.is_some() {
            "X-Ray   Enter confirm   Esc cancel".into()
        } else {
            "Output".into()
        };
        let mut output = edit.as_ref().unwrap_or(&repo.output).as_str();
        let review;
        if let Some(text) = &edit {
            if field.is_none() {
                review = format!("{}\n\n{}", preview(text), text);
                output = &review;
            }
        }
        let header=format!(" GitGlass   {}   {}   {}\n Tab cycle   Enter inspect   d diff   s stage   u unstage   a actions   r refresh   PgUp/Dn output   x cancel   q quit",repo.branch,repo.root.display(),if repo.busy{"RUNNING"}else{""});
        let footer = format!("{notice}   {path}  {hash}\n{ENV}");
        term.draw(|f| {
            let [top, body, bottom] = Layout::vertical([
                Constraint::Length(2),
                Constraint::Min(2),
                Constraint::Length(2),
            ])
            .areas(f.area());
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)]).areas(body);
            f.render_widget(Paragraph::new(header).cyan(), top);
            let height = left.height.saturating_sub(2) as usize;
            let start = (idx + 1).saturating_sub(height);
            let lines = (start..count.min(start + height))
                .map(|i| {
                    let s = match page {
                        0 => graph_row(&repo.graph[i]),
                        1 => format!("{} {}", repo.changes[i].xy, repo.changes[i].path),
                        2 => files[i]
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into(),
                        3 => format!("{}  {:?}", actions[i].label, actions[i].steps),
                        _ => format!("{:?} git {:?}", repo.history[i].code, repo.history[i].args),
                    };
                    if i == idx {
                        Line::from(s).black().on_cyan()
                    } else {
                        Line::from(s)
                    }
                })
                .collect::<Vec<_>>();
            let name = [
                "Graph",
                "Changes",
                "Files (Backspace up)",
                "Actions",
                "History",
            ][page];
            f.render_widget(
                Paragraph::new(lines).block(Block::bordered().title(name)),
                left,
            );
            let content = Paragraph::new(output)
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0))
                .block(Block::bordered().title(title));
            f.render_widget(content, right);
            f.render_widget(Paragraph::new(footer).yellow(), bottom);
        })?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if let Some(mut text) = edit.take() {
            match key.code {
                K::Esc => {
                    field = None;
                    notice.clear();
                    continue;
                }
                K::Enter => {
                    if let Some((mut a, i)) = field.take() {
                        a.fields[i].value = text;
                        if i + 1 < a.fields.len() {
                            edit = Some(a.fields[i + 1].value.clone());
                            field = Some((a, i + 1))
                        } else {
                            match a.expand(&path, &hash) {
                                Ok(v) => edit = Some(draft(v)),
                                Err(e) => notice = e,
                            }
                        }
                    } else {
                        match repo.execute(&text) {
                            Ok(()) => notice.clear(),
                            Err(e) => {
                                notice = e;
                                edit = Some(text)
                            }
                        }
                    }
                    continue;
                }
                K::Backspace => {
                    text.pop();
                }
                K::Char(c) => text.push(c),
                _ => {}
            }
            edit = Some(text);
            continue;
        }
        let one = |cmd: &str| {
            let mut v = words(cmd);
            if !path.is_empty() {
                v.push(path.clone());
            }
            draft(vec![v])
        };
        let mut code = key.code;
        let mods = key.modifiers;
        let name = match code {
            K::Char(c) => c.to_string(),
            K::Enter => "Enter".into(),
            _ => String::new(),
        };
        let shortcut = format!(
            "{}{}{}{}",
            if mods.contains(event::KeyModifiers::CONTROL) {
                "Ctrl+"
            } else {
                ""
            },
            if mods.contains(event::KeyModifiers::ALT) {
                "Alt+"
            } else {
                ""
            },
            if mods.contains(event::KeyModifiers::SHIFT) {
                "Shift+"
            } else {
                ""
            },
            name
        );
        let mut idx = idx;
        if !name.is_empty() {
            if let Some(i) = actions
                .iter()
                .position(|a| a.shortcut.eq_ignore_ascii_case(&shortcut))
            {
                page = 3;
                pos[3] = i;
                idx = i;
                code = K::Enter;
            }
        }
        match code {
            K::Char('q') => return Ok(()),
            K::Char('x') => repo.cancel(),
            K::Char('r') => {
                repo.refresh();
                match parse(&config()) {
                    Ok(a) => actions = a,
                    Err(e) => notice = e,
                }
            }
            K::Tab => page = (page + 1) % 5,
            K::Char('a') => page = 3,
            K::Up => pos[page] = idx.saturating_sub(1),
            K::Down => pos[page] += 1,
            K::PageDown => scroll = scroll.saturating_add(8),
            K::PageUp => scroll = scroll.saturating_sub(8),
            K::Char('d') => edit = Some(one("diff --")),
            K::Char('s') if !path.is_empty() => edit = Some(one("add --")),
            K::Char('u') if !path.is_empty() => edit = Some(one("restore --staged --")),
            K::Backspace if page == 2 && dir != repo.root => {
                dir.pop();
                files = list(&dir);
                pos[2] = 0
            }
            K::Enter if count > 0 || (page == 3 && !actions.is_empty()) => match page {
                0 => edit = Some(draft(vec![vec!["show".into(), hash.clone()]])),
                2 if files[idx].is_dir() && !files[idx].is_symlink() => {
                    dir = files[idx].clone();
                    files = list(&dir);
                    pos[2] = 0
                }
                1 | 2 => edit = Some(one("diff --")),
                3 => {
                    let mut a = actions[idx].clone();
                    for f in &mut a.fields {
                        if f.name == "message" && f.value.is_empty() {
                            f.value = settings.template.clone()
                        }
                    }
                    if !repo.enabled(&a)
                        || (a.context == "path" && path.is_empty())
                        || (a.context == "hash" && hash.is_empty())
                    {
                        notice = "Disabled".into()
                    } else if let Some(first) = a.fields.first() {
                        edit = Some(first.value.clone());
                        field = Some((a, 0))
                    } else {
                        match a.expand(&path, &hash) {
                            Ok(v) => edit = Some(draft(v)),
                            Err(e) => notice = e,
                        }
                    }
                }
                _ => {
                    repo.output = describe(&repo.history[idx]);
                    scroll = 0
                }
            },
            _ => {}
        }
        if edit.is_some() {
            scroll = 0;
            notice =
                "WARNING: may overwrite files or publish history. Review before running.".into()
        }
    }
}
fn list(dir: &PathBuf) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name() != ".git")
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

fn graph_row(c: &Commit) -> String {
    let mut lanes = vec![' '; c.lane + 1];
    for &(a, b) in &c.edges {
        lanes.resize(lanes.len().max(a + 1), ' ');
        lanes[a] = match a.cmp(&b) {
            std::cmp::Ordering::Less => '╲',
            std::cmp::Ordering::Greater => '╱',
            _ => '│',
        }
    }
    lanes[c.lane] = if c.parents.contains(' ') {
        '◆'
    } else {
        '●'
    };
    format!(
        "{} {} {} {}",
        lanes.iter().collect::<String>(),
        &c.hash[..7],
        c.refs,
        c.title
    )
}
