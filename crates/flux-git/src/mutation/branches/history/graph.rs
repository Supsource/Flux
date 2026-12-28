//! A lane waits for exactly one commit. Only real parent IDs extend the frontier.
use super::{Issue, Result};
#[derive(Default)]
pub struct Layout {
    lanes: Vec<Option<(String, usize)>>,
    serial: usize,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub lane: usize,
    pub color: usize,
    pub incoming: bool,
    pub through: Vec<(usize, usize)>,
    pub parents: Vec<(usize, usize)>,
    pub clipped: bool,
}
pub const VISIBLE: usize = 10;
impl Layout {
    fn reserve(&mut self, id: &str, preferred: Option<(usize, usize)>) -> Result<(usize, usize)> {
        if let Some((i, Some((_, color)))) = self
            .lanes
            .iter()
            .enumerate()
            .find(|(_, v)| v.as_ref().is_some_and(|(key, _)| key == id))
        {
            return Ok((i, *color));
        }
        let (i, color) = preferred.unwrap_or_else(|| {
            self.serial += 1;
            (
                self.lanes
                    .iter()
                    .position(Option::is_none)
                    .unwrap_or(self.lanes.len()),
                self.serial - 1,
            )
        });
        if i >= 4096 {
            return Err(Issue::History);
        }
        if i == self.lanes.len() {
            self.lanes.push(None)
        }
        self.lanes[i] = Some((id.into(), color));
        Ok((i, color))
    }
    pub fn push(&mut self, id: &str, parents: &[String]) -> Result<Node> {
        let prev = self.serial;
        let (lane, color) = self.reserve(id, None)?;
        self.lanes[lane] = None;
        let mut n = Node {
            lane,
            color,
            incoming: prev == self.serial,
            ..Default::default()
        };
        for (i, v) in self.lanes.iter().enumerate() {
            if let Some((_, k)) = v {
                if i < VISIBLE {
                    n.through.push((i, *k))
                } else {
                    n.clipped = true
                }
            }
        }
        for (i, p) in parents.iter().enumerate() {
            let edge = self.reserve(p, (i == 0).then_some((lane, color)))?;
            n.clipped |= edge.0 >= VISIBLE;
            n.parents.push(edge);
        }
        n.clipped |= lane >= VISIBLE;
        Ok(n)
    }
}
#[test]
fn octopus_and_shared_root() {
    let mut g = Layout::default();
    let m = g.push("m", &["a".into(), "b".into(), "c".into()]).unwrap();
    assert_eq!(m.parents, [(0, 0), (1, 1), (2, 2)]);
    for (i, id) in ["a", "b", "c"].into_iter().enumerate() {
        let n = g.push(id, &["root".into()]).unwrap();
        assert!(n.incoming);
        assert_eq!(n.lane, i);
        assert_eq!(n.parents, [(0, 0)]);
    }
    let r = g.push("root", &[]).unwrap();
    assert!(r.incoming && r.through.is_empty());
    assert!(!g.push("other", &[]).unwrap().incoming);
}
