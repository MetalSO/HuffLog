use std::io::{self, Write};

pub type Counts = [u64; 256];
pub type Codes = [Vec<u8>; 256];

pub enum Node {
    Leaf(u8, u64),
    Branch(u64, Box<Node>, Box<Node>),
}
impl Node {
    pub fn weight(&self) -> u64 {
        match self {
            Self::Leaf(_, w) | Self::Branch(w, ..) => *w,
        }
    }
    pub fn join(a: Node, b: Node) -> Self {
        Self::Branch(a.weight() + b.weight(), Box::new(a), Box::new(b))
    }
    fn paths(&self, path: &mut Vec<u8>, table: &mut Codes) {
        match self {
            Self::Leaf(c, _) => {
                table[*c as usize] = if path.is_empty() {
                    vec![0]
                } else {
                    path.clone()
                }
            }
            Self::Branch(_, l, r) => {
                for (bit, child) in [(0, l), (1, r)] {
                    path.push(bit);
                    child.paths(path, table);
                    path.pop();
                }
            }
        }
    }
}

// 同权时按序号比较。叶节点按字节值编号，内部节点按生成顺序编号。
struct Entry {
    node: Node,
    id: usize,
}
impl Entry {
    fn key(&self) -> (u64, usize) {
        (self.node.weight(), self.id)
    }
}
struct Heap(Vec<Entry>);
impl Heap {
    fn down(&mut self, mut i: usize) {
        let a = &mut self.0;
        while 2 * i + 1 < a.len() {
            let mut j = 2 * i + 1;
            if j + 1 < a.len() && a[j + 1].key() < a[j].key() {
                j += 1
            }
            if a[i].key() <= a[j].key() {
                break;
            }
            a.swap(i, j);
            i = j;
        }
    }
    fn pop(&mut self) -> Entry {
        let min = self.0.swap_remove(0);
        self.down(0);
        min
    }
    fn push(&mut self, e: Entry) {
        let mut i = self.0.len();
        self.0.push(e);
        while i > 0 {
            let p = (i - 1) / 2;
            if self.0[p].key() <= self.0[i].key() {
                break;
            }
            self.0.swap(p, i);
            i = p;
        }
    }
}

pub fn build(freq: &Counts, steps: bool) -> Option<Node> {
    let mut heap = Heap(
        freq.iter()
            .enumerate()
            .filter(|&(_, w)| *w > 0)
            .map(|(id, &w)| Entry {
                node: Node::Leaf(id as u8, w),
                id,
            })
            .collect(),
    );
    for i in (0..heap.0.len() / 2).rev() {
        heap.down(i)
    }
    let mut id = 256;
    while heap.0.len() > 1 {
        let a = heap.pop();
        let b = heap.pop();
        if steps {
            println!(
                "#{}({}) + #{}({}) -> #{id}({})",
                a.id,
                a.node.weight(),
                b.id,
                b.node.weight(),
                a.node.weight() + b.node.weight()
            )
        }
        heap.push(Entry {
            node: Node::join(a.node, b.node),
            id,
        });
        id += 1;
    }
    heap.0.pop().map(|e| e.node)
}
pub fn codes(root: Option<&Node>) -> Codes {
    let mut table = std::array::from_fn(|_| vec![]);
    if let Some(node) = root {
        node.paths(&mut vec![], &mut table)
    }
    table
}
pub fn label(c: u8) -> String {
    match c {
        b' ' => "SPACE".into(),
        b'\n' => "LF".into(),
        b'\r' => "CR".into(),
        b'\t' => "TAB".into(),
        b'!'..=b'~' => c.escape_ascii().to_string(),
        _ => format!("0x{c:02X}"),
    }
}
pub fn draw(root: Option<&Node>, mut out: impl Write, dot: bool) -> io::Result<()> {
    fn visit(n: &Node, out: &mut impl Write, dot: bool, path: &str) -> io::Result<()> {
        let name = match n {
            Node::Leaf(c, w) => format!("{} ({w})", label(*c)),
            Node::Branch(w, ..) => w.to_string(),
        };
        if dot {
            let color = if matches!(n, Node::Leaf(..)) {
                "#b7eddc"
            } else {
                "#e0ecff"
            };
            writeln!(out, "n{path} [label={name:?},fillcolor=\"{color}\"];")?;
        } else {
            writeln!(
                out,
                "{}{} {name}",
                "  ".repeat(path.len()),
                path.chars().last().unwrap_or('*')
            )?
        }
        if let Node::Branch(_, l, r) = n {
            for (bit, child) in [(0, l), (1, r)] {
                if dot {
                    writeln!(out, "n{path} -> n{path}{bit} [label=\"{bit}\"];")?
                }
                visit(child, out, dot, &format!("{path}{bit}"))?;
            }
        }
        Ok(())
    }
    if dot {
        writeln!(
            out,
            "digraph HuffLog {{\nnode [style=filled,shape=ellipse];"
        )?
    }
    if let Some(n) = root {
        visit(n, &mut out, dot, "")?
    }
    if dot {
        writeln!(out, "}}")?
    }
    Ok(())
}
