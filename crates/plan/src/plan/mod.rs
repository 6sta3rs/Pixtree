//! Plan: format tekstowy, edycja, zależności i sprawdzanie.
mod after;
mod check;
mod edit;
mod graph;
mod order;
mod places;
mod text;
mod ties;

pub use after::follow;
pub use check::{standing, vol_of};
pub use edit::Index;
pub use graph::{exists, gone, graph, Graph};
pub use ties::{spare, Ties};

use crate::{Kind, Op};

const KINDS: [(&str, Kind); 5] = [
    ("move", Kind::Move),
    ("copy", Kind::Copy),
    ("rename", Kind::Rename),
    ("delete", Kind::Delete),
    ("add", Kind::NewDir),
];
const STATUS: [&str; 3] = ["open", "doing", "done"];
impl Kind {
    /// Po operacji źródła już nie ma.
    pub(crate) fn takes(self) -> bool {
        matches!(self, Kind::Move | Kind::Rename | Kind::Delete)
    }
    pub(crate) fn moves(self) -> bool {
        matches!(self, Kind::Move | Kind::Rename)
    }
}
impl Op {
    pub(crate) fn target(&self) -> Option<&str> {
        match self.kind {
            Kind::Delete => None,
            Kind::NewDir => Some(&self.src),
            _ => Some(&self.dst),
        }
    }
}
