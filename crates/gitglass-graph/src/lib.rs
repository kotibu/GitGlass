#[derive(Default, Debug)]
pub struct Commit {
    pub hash: String,
    pub parents: String,
    pub author: String,
    pub date: String,
    pub refs: String,
    pub title: String,
    pub body: String,
    pub lane: usize,
    pub edges: Vec<(usize, usize)>,
}
pub const FORMAT: &str = "--format=%H%x00%P%x00%an%x00%as%x00%D%x00%s%x00%b%x00";
pub fn parse(data: &str) -> Vec<Commit> {
    let mut lanes: Vec<&str> = vec![];
    let mut result = vec![];
    let mut fields = data.split('\0');
    while let Some(hash) = fields.next() {
        let hash = hash.trim();
        if hash.len() < 7 {
            break;
        }
        let parents = fields.next().unwrap_or_default();
        let lane = lanes.iter().position(|v| *v == hash).unwrap_or(lanes.len());
        if lane == lanes.len() {
            lanes.push(hash)
        }
        let mut next = lanes.clone();
        next.remove(lane);
        for (i, p) in parents.split_whitespace().enumerate() {
            if !next.contains(&p) {
                next.insert((lane + i).min(next.len()), p)
            }
        }
        let mut edges = vec![];
        let positions: std::collections::HashMap<_, _> = next
            .iter()
            .copied()
            .enumerate()
            .map(|(i, h)| (h, i))
            .collect();
        for (i, h) in lanes.iter().enumerate() {
            if i == lane {
                edges.extend(parents.split_whitespace().map(|p| (i, positions[p])))
            } else if let Some(&j) = positions.get(h) {
                edges.push((i, j))
            }
        }
        lanes = next;
        let mut field = || fields.next().unwrap_or_default().to_owned();
        result.push(Commit {
            hash: hash.into(),
            parents: parents.into(),
            author: field(),
            date: field(),
            refs: field(),
            title: field(),
            body: field(),
            lane,
            edges,
        });
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_linear_history() {
        use std::fmt::Write;
        let mut input = String::new();
        for i in 0..50000 {
            writeln!(
                input,
                "{i:040x}\0{:040x}\0A\x002026-01-01\0\0title\0body\0",
                i + 1
            )
            .unwrap();
        }
        let graph = parse(&input);
        assert_eq!(graph.len(), 50000);
        assert!(graph.iter().all(|c| c.lane == 0 && c.edges == [(0, 0)]));
    }
}
