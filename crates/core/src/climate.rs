//! Climate parameter lists and the vanilla R-tree nearest-neighbour search.

use serde_json::Value;

pub const DIMS: usize = 7;

#[inline]
pub fn quantize(v: f32) -> i64 {
    (v * 10000.0f32) as i64
}

#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub min: i64,
    pub max: i64,
}

impl Param {
    #[inline]
    fn dist(&self, t: i64) -> i64 {
        let l = t - self.max;
        let m = self.min - t;
        if l > 0 {
            l
        } else {
            m.max(0)
        }
    }
    fn union(&self, o: &Param) -> Param {
        Param {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }
    fn from_json(v: Option<&Value>) -> Param {
        match v {
            Some(Value::Number(n)) => {
                let q = quantize(n.as_f64().unwrap_or(0.0) as f32);
                Param { min: q, max: q }
            }
            Some(Value::Array(a)) if a.len() == 2 => {
                let lo = quantize(a[0].as_f64().unwrap_or(0.0) as f32);
                let hi = quantize(a[1].as_f64().unwrap_or(0.0) as f32);
                Param { min: lo, max: hi }
            }
            Some(Value::Object(o)) => {
                let lo = quantize(o.get("min").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
                let hi = quantize(o.get("max").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
                Param { min: lo, max: hi }
            }
            _ => Param { min: 0, max: 0 },
        }
    }
}

pub type Space = [Param; DIMS];

pub fn parse_point(v: &Value) -> Space {
    let g = |k: &str| Param::from_json(v.get(k));
    let off = quantize(v.get("offset").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
    [
        g("temperature"),
        g("humidity"),
        g("continentalness"),
        g("erosion"),
        g("depth"),
        g("weirdness"),
        Param { min: off, max: off },
    ]
}

enum RNode {
    Leaf { space: Space, idx: u32 },
    Sub { space: Space, children: Vec<RNode> },
}

impl RNode {
    fn space(&self) -> &Space {
        match self {
            RNode::Leaf { space, .. } | RNode::Sub { space, .. } => space,
        }
    }
    #[inline]
    fn dist(&self, t: &[i64; DIMS]) -> i64 {
        let s = self.space();
        let mut r = 0i64;
        for i in 0..DIMS {
            let d = s[i].dist(t[i]);
            r += d * d;
        }
        r
    }
}

fn sub(children: Vec<RNode>) -> RNode {
    let mut space = [Param {
        min: i64::MAX,
        max: i64::MIN,
    }; DIMS];
    for c in &children {
        for i in 0..DIMS {
            space[i] = space[i].union(&c.space()[i]);
        }
    }
    RNode::Sub { space, children }
}

const CHILDREN: usize = 6;

fn mid(p: &Param) -> i64 {
    (p.min + p.max) / 2
}

fn sort_nodes(nodes: &mut [RNode], start: usize, abs: bool) {
    nodes.sort_by(|a, b| {
        for j in 0..DIMS {
            let d = (start + j) % DIMS;
            let mut x = mid(&a.space()[d]);
            let mut y = mid(&b.space()[d]);
            if abs {
                x = x.abs();
                y = y.abs();
            }
            match x.cmp(&y) {
                std::cmp::Ordering::Equal => continue,
                o => return o,
            }
        }
        std::cmp::Ordering::Equal
    });
}

fn bucket_size(n: usize) -> usize {
    (CHILDREN as f64).powf(((n as f64 - 0.01).ln() / (CHILDREN as f64).ln()).floor()) as usize
}

fn sort_idx(nodes: &[RNode], idx: &mut [usize], start: usize, abs: bool) {
    idx.sort_by(|&a, &b| {
        for j in 0..DIMS {
            let d = (start + j) % DIMS;
            let mut x = mid(&nodes[a].space()[d]);
            let mut y = mid(&nodes[b].space()[d]);
            if abs {
                x = x.abs();
                y = y.abs();
            }
            match x.cmp(&y) {
                std::cmp::Ordering::Equal => continue,
                o => return o,
            }
        }
        std::cmp::Ordering::Equal
    });
}

fn bucket_cost(nodes: &[RNode], idx: &[usize], n: usize) -> i64 {
    idx.chunks(n)
        .map(|ch| {
            let mut s = [Param {
                min: i64::MAX,
                max: i64::MIN,
            }; DIMS];
            for &x in ch {
                for i in 0..DIMS {
                    s[i] = s[i].union(&nodes[x].space()[i]);
                }
            }
            s.iter().map(|p| (p.max - p.min).abs()).sum::<i64>()
        })
        .sum()
}

fn build(mut nodes: Vec<RNode>) -> RNode {
    if nodes.len() == 1 {
        return nodes.pop().unwrap();
    }
    if nodes.len() <= CHILDREN {
        nodes.sort_by_key(|n| n.space().iter().map(|p| mid(p).abs()).sum::<i64>());
        return sub(nodes);
    }
    // Like vanilla: the list is re-sorted in place for every dimension (so ties keep the
    // order of the previous sort) and the bucketing of the best dimension is kept.
    let mut idx: Vec<usize> = (0..nodes.len()).collect();
    let n = bucket_size(nodes.len());
    let mut best = i64::MAX;
    let mut best_order: Vec<usize> = vec![];
    let mut best_dim = 0;
    for d in 0..DIMS {
        sort_idx(&nodes, &mut idx, d, false);
        let c = bucket_cost(&nodes, &idx, n);
        if c < best {
            best = c;
            best_dim = d;
            best_order = idx.clone();
        }
    }
    let mut slots: Vec<Option<RNode>> = nodes.into_iter().map(Some).collect();
    let mut buckets: Vec<RNode> = best_order
        .chunks(n)
        .map(|ch| sub(ch.iter().map(|&i| slots[i].take().unwrap()).collect()))
        .collect();
    sort_nodes(&mut buckets, best_dim, true);
    let children = buckets
        .into_iter()
        .map(|b| match b {
            RNode::Sub { children, .. } => build(children),
            leaf => leaf,
        })
        .collect();
    sub(children)
}

pub struct ParamList {
    root: RNode,
    pub entries: usize,
    leaves: Vec<(Space, u32)>,
}

impl ParamList {
    pub fn new(points: Vec<(Space, u32)>) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        let entries = points.len();
        let leaves_v = points.clone();
        let leaves = points
            .into_iter()
            .enumerate()
            .map(|(i, (space, _))| RNode::Leaf {
                space,
                idx: i as u32,
            })
            .collect();
        Some(Self {
            root: build(leaves),
            entries,
            leaves: leaves_v,
        })
    }

    /// Nearest entry. `hint` is the previously returned leaf (the game keeps one per thread,
    /// which makes results order-dependent on exact ties, MC-241546); pass u32::MAX for none.
    pub fn find(&self, t: &[i64; DIMS], hint: &mut u32) -> u32 {
        let mut best_idx = *hint;
        let mut best_d = i64::MAX;
        if let Some((sp, _)) = self.leaves.get(best_idx as usize) {
            best_d = 0;
            for i in 0..DIMS {
                let d = sp[i].dist(t[i]);
                best_d += d * d;
            }
        }
        search(&self.root, t, &mut best_idx, &mut best_d);
        *hint = best_idx;
        self.leaves.get(best_idx as usize).map(|l| l.1).unwrap_or(0)
    }
}

fn search(node: &RNode, t: &[i64; DIMS], best: &mut u32, best_d: &mut i64) {
    match node {
        RNode::Leaf { idx, .. } => {
            let d = node.dist(t);
            if d < *best_d {
                *best_d = d;
                *best = *idx;
            }
        }
        RNode::Sub { children, .. } => {
            for c in children {
                let d = c.dist(t);
                if *best_d <= d {
                    continue;
                }
                match c {
                    RNode::Leaf { idx, .. } => {
                        *best_d = d;
                        *best = *idx;
                    }
                    _ => search(c, t, best, best_d),
                }
            }
        }
    }
}

#[inline]
pub fn target(t: f64, h: f64, c: f64, e: f64, d: f64, w: f64) -> [i64; DIMS] {
    [
        quantize(t as f32),
        quantize(h as f32),
        quantize(c as f32),
        quantize(e as f32),
        quantize(d as f32),
        quantize(w as f32),
        0,
    ]
}
