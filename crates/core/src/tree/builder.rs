//! Składanie drzewa z węzłów.
use super::{tick, Id, Node, Tree, DIR, ROOT};

#[derive(Default)]
/// Składanie drzewa w dowolnej kolejności (rodzic może przyjść po dziecku), na końcu `finish`.
pub struct Builder {
    nodes: Vec<Node>,
    names: Vec<u8>,
    /// po `graft`: stary numer węzła -> nowy
    pub(super) map: Vec<Id>,
}
impl Builder {
    /// `root`: "C:\\" albo "D:\\Folder"
    pub fn new(cap: usize) -> Self {
        let mut b = Builder { nodes: Vec::with_capacity(cap + 1), names: Vec::with_capacity(cap * 40), map: vec![] };
        b.push(ROOT, "", 0, 0, 0, DIR);
        b
    }
    pub fn push(&mut self, parent: Id, name: &str, size: u64, alloc: u64, mtime: u32, flags: u16) -> Id {
        let id = self.nodes.len() as Id;
        let name = if name.len() > u16::MAX as usize { "?" } else { name };
        let off = self.names.len();
        assert!(
            off + name.len() < u32::MAX as usize && id < u32::MAX,
            "{}",
            crate::tr!("za dużo plików", "too many files")
        );
        self.names.extend_from_slice(name.as_bytes());
        self.nodes.push(Node {
            name_off: off as u32,
            name_len: name.len() as u16,
            flags,
            parent,
            files: (flags & DIR == 0) as u32,
            size,
            alloc,
            mtime,
            ..Default::default()
        });
        id
    }
    pub fn set_parent(&mut self, id: Id, parent: Id) {
        self.nodes[id as usize].parent = parent
    }
    pub fn node_mut(&mut self, id: Id) -> &mut Node {
        &mut self.nodes[id as usize]
    }
    pub(super) fn seen(&self, old: Id) -> Id {
        self.map[old as usize]
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    pub fn finish(self, root: &str) -> Tree {
        let mut lap = std::time::Instant::now();
        let Builder { mut nodes, names, .. } = self;
        let n = nodes.len();
        for x in nodes.iter_mut() {
            if x.parent as usize >= n {
                x.parent = ROOT
            }
        }
        for i in 1..n {
            let p = nodes[i].parent as usize;
            nodes[p].kids_len += 1
        }
        let mut off = 0;
        for x in nodes.iter_mut() {
            x.kids_off = off;
            off += x.kids_len;
            x.kids_len = 0
        }
        let mut kids = vec![0; off as usize];
        for i in 1..n {
            let p = nodes[i].parent as usize;
            kids[(nodes[p].kids_off + nodes[p].kids_len) as usize] = i as Id;
            nodes[p].kids_len += 1;
        }
        crate::lap(&mut lap, "finish: dzieci");
        // kolejność od korzenia; węzły w pętli (uszkodzone dane) nie są osiągalne i nie wejdą do sumy
        let up = |nodes: &mut Vec<Node>, i: usize| {
            let x = nodes[i];
            let p = &mut nodes[x.parent as usize];
            p.size += x.size;
            p.alloc += x.alloc;
            p.files += x.files
        };
        if (1..n).all(|i| (nodes[i].parent as usize) < i) {
            // rodzic zawsze przed dzieckiem (zwykły skan, zapisany skan): pętli nie ma, wystarczy przejść od końca
            for i in (1..n).rev() {
                up(&mut nodes, i)
            }
        } else {
            let mut order = Vec::with_capacity(n);
            order.push(ROOT);
            let mut i = 0;
            while i < order.len() {
                let x = nodes[order[i] as usize];
                order.extend(
                    kids[x.kids_off as usize..(x.kids_off + x.kids_len) as usize].iter().filter(|&&k| k != ROOT),
                );
                i += 1;
            }
            for &i in order.iter().skip(1).rev() {
                up(&mut nodes, i as usize)
            }
        }
        crate::lap(&mut lap, "finish: sumy");
        let mut t = Tree {
            root: root.to_string(),
            nodes,
            names,
            kids,
            denied: vec![],
            secs: 0.0,
            fast: false,
            scanned_at: 0,
            journal: (0, 0),
            serial: 0,
            dirs: vec![],
            order: (tick(), 0),
        };
        for i in 0..n as Id {
            t.sort_kids(i)
        }
        crate::lap(&mut lap, "finish: sortowanie");
        t
    }
}
