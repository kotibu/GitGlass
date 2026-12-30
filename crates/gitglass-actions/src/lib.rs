use std::collections::VecDeque;
type Result<T> = std::result::Result<T, String>;
#[derive(Default, Clone, Debug)]
pub struct Input {
    pub name: String,
    pub kind: String,
    pub options: Vec<String>,
    pub value: String,
    pub required: bool,
}
#[derive(Default, Clone, Debug)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub shortcut: String,
    pub panel: String,
    pub context: String,
    pub condition: String,
    pub confirm: bool,
    pub fields: Vec<Input>,
    pub steps: Vec<Vec<String>>,
    pub success: Vec<String>,
}
impl Action {
    pub fn enabled(&self, staged: usize, changes: usize) -> bool {
        match self.condition.as_str() {
            "staged_count > 0" => staged > 0,
            "changes_count > 0" => changes > 0,
            "" => true,
            _ => false,
        }
    }
    pub fn expand(&self, path: &str, hash: &str) -> Result<Vec<Vec<String>>> {
        for f in &self.fields {
            if f.required && f.value.trim().is_empty() {
                return Err(format!("Required: {}", f.name));
            }
        }
        self.steps
            .iter()
            .map(|s| {
                s[1..]
                    .iter()
                    .map(|arg| {
                        let mut rest = arg.as_str();
                        let mut out = String::new();
                        while let Some((before, after)) = rest.split_once("${") {
                            out += before;
                            let (key, tail) = after.split_once('}').ok_or("Missing }")?;
                            out += match key {
                                "path" => path,
                                "hash" => hash,
                                _ => {
                                    &self
                                        .fields
                                        .iter()
                                        .find(|f| f.name == key)
                                        .ok_or_else(|| format!("Unknown variable {key}"))?
                                        .value
                                }
                            };
                            rest = tail;
                        }
                        out += rest;
                        Ok(out)
                    })
                    .collect()
            })
            .collect()
    }
}
struct Parser(VecDeque<String>);
impl Parser {
    fn pop(&mut self) -> Result<String> {
        self.0.pop_front().ok_or("Unexpected EOF".into())
    }
    fn eat(&mut self, t: &str) -> bool {
        if self.0.front().is_some_and(|s| s == t) {
            self.0.pop_front();
            true
        } else {
            false
        }
    }
    fn need(&mut self, t: &str) -> Result<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(format!("Expected {t} near {:?}", self.0.front()))
        }
    }
    fn value(&mut self) -> Result<String> {
        let s = self.pop()?;
        if s.starts_with('"') {
            serde_json::from_str(&s).map_err(|e| e.to_string())
        } else {
            Ok(s)
        }
    }
    fn list(&mut self) -> Result<Vec<String>> {
        self.need("[")?;
        let mut v = vec![];
        while !self.eat("]") {
            v.push(self.value()?);
            if !self.eat(",") {
                self.need("]")?;
                break;
            }
        }
        Ok(v)
    }
    fn boolean(&mut self) -> Result<bool> {
        self.pop()?.parse().map_err(|_| "Expected boolean".into())
    }
    fn action(&mut self) -> Result<Action> {
        self.need("button")?;
        let id = self.value()?;
        let mut a = Action {
            label: id.clone(),
            id,
            ..Default::default()
        };
        self.need("{")?;
        let mut pre = vec![];
        let mut post = vec![];
        while !self.eat("}") {
            let key = self.pop()?;
            match key.as_str() {
                "input" => {
                    let mut f = Input {
                        name: self.value()?,
                        kind: "text".into(),
                        ..Default::default()
                    };
                    self.need("{")?;
                    while !self.eat("}") {
                        let k = self.pop()?;
                        self.need("=")?;
                        match k.as_str() {
                            "type" => f.kind = self.value()?,
                            "required" => f.required = self.boolean()?,
                            "options" => f.options = self.list()?,
                            "default" => f.value = self.value()?,
                            _ => return Err(k),
                        }
                    }
                    match f.kind.as_str() {
                        "text" => {}
                        "toggle" => f.value = (f.value == "true").to_string(),
                        "select" if !f.options.is_empty() => {
                            if !f.options.contains(&f.value) {
                                f.value = f.options[0].clone()
                            }
                        }
                        _ => return Err("Invalid input type/options".into()),
                    }
                    if a.fields.iter().any(|x| x.name == f.name)
                        || matches!(f.name.as_str(), "path" | "hash")
                    {
                        return Err("Duplicate or reserved field".into());
                    }
                    a.fields.push(f)
                }
                "steps" | "pre" | "post" => {
                    self.need("{")?;
                    while !self.eat("}") {
                        self.need("run")?;
                        let v = self.list()?;
                        match key.as_str() {
                            "pre" => pre.push(v),
                            "post" => post.push(v),
                            _ => a.steps.push(v),
                        }
                    }
                }
                _ => {
                    self.need("=")?;
                    match key.as_str() {
                        "label" => a.label = self.value()?,
                        "icon" => a.icon = self.value()?,
                        "shortcut" => a.shortcut = self.value()?,
                        "panel" => a.panel = self.value()?,
                        "context" => a.context = self.value()?,
                        "enabled_when" => a.condition = self.value()?,
                        "confirm" => a.confirm = self.boolean()?,
                        "command" => a.steps.push(self.list()?),
                        "on_success" => a.success = self.list()?,
                        _ => return Err(format!("Unknown property {key}")),
                    }
                }
            }
        }
        if a.steps.is_empty()
            || !a.enabled(1, 1)
            || a.success
                .iter()
                .any(|s| !matches!(s.as_str(), "refresh_status" | "refresh_graph"))
        {
            return Err(format!("Invalid action {}", a.id));
        }
        pre.append(&mut a.steps);
        pre.append(&mut post);
        a.steps = pre;
        if a.steps.iter().any(|v| v.len() < 2 || v[0] != "git") {
            return Err("Expected git and arguments".into());
        }
        let mut check = a.clone();
        for f in &mut check.fields {
            f.required = false
        }
        check.expand("", "")?;
        Ok(a)
    }
}
pub fn parse(mut s: &str) -> Result<Vec<Action>> {
    let mut tokens = VecDeque::new();
    while !s.trim_start().is_empty() {
        s = s.trim_start();
        let n = if s.starts_with('"') {
            let mut it = serde_json::Deserializer::from_str(s).into_iter::<String>();
            it.next().unwrap().map_err(|e| e.to_string())?;
            it.byte_offset()
        } else {
            s.find(|c: char| c.is_whitespace() || "{}[]=,\"".contains(c))
                .unwrap_or(s.len())
                .max(1)
        };
        tokens.push_back(s[..n].to_string());
        s = &s[n..]
    }
    let mut p = Parser(tokens);
    let mut out: Vec<Action> = vec![];
    while !p.0.is_empty() {
        let a = p.action()?;
        if out.iter().any(|x| x.id == a.id) {
            return Err("Duplicate button".into());
        }
        out.push(a)
    }
    Ok(out)
}
