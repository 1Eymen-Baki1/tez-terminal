//! Sekme içindeki panellerin ağacı.

use crate::term_view::TermView;
use gpui::{Bounds, Entity, Pixels, SharedString};
use std::cell::Cell;
use std::rc::Rc;

pub struct Pane {
    pub id: u64,
    pub title: SharedString,
    pub view: Entity<TermView>,
}

pub enum Node<P> {
    Leaf(P),
    Split(Box<Split<P>>),
}

pub struct Split<P> {
    pub id: u64,
    /// `true`: alt alta, `false`: yan yana.
    pub stacked: bool,
    /// İlk tarafın payı, 0-1.
    pub ratio: f32,
    pub area: Rc<Cell<Bounds<Pixels>>>,
    pub first: Node<P>,
    pub second: Node<P>,
}

pub trait HasId {
    fn id(&self) -> u64;
}

impl HasId for Pane {
    fn id(&self) -> u64 {
        self.id
    }
}

impl<P: HasId> Node<P> {
    pub fn leaves(&self) -> Vec<&P> {
        match self {
            Node::Leaf(p) => vec![p],
            Node::Split(s) => {
                let mut v = s.first.leaves();
                v.extend(s.second.leaves());
                v
            }
        }
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut P> {
        match self {
            Node::Leaf(p) => (p.id() == id).then_some(p),
            Node::Split(s) => match s.first.find_mut(id) {
                Some(p) => Some(p),
                None => s.second.find_mut(id),
            },
        }
    }

    pub fn split_mut(&mut self, id: u64) -> Option<&mut Split<P>> {
        let Node::Split(s) = self else { return None };
        if s.id == id {
            return Some(s);
        }
        match s.first.split_mut(id) {
            Some(s) => Some(s),
            None => s.second.split_mut(id),
        }
    }

    /// Panele en yakın uygun çizgiyi verilen yöne kaydırır.
    pub fn nudge(&mut self, id: u64, dir: Dir) -> bool {
        let Node::Split(s) = self else { return false };
        if !s.first.leaves().iter().chain(&s.second.leaves()).any(|p| p.id() == id) {
            return false;
        }
        if s.first.nudge(id, dir) || s.second.nudge(id, dir) {
            return true;
        }
        if s.stacked != matches!(dir, Dir::Up | Dir::Down) {
            return false;
        }
        let step = if matches!(dir, Dir::Right | Dir::Down) { 0.04 } else { -0.04 };
        s.ratio = (s.ratio + step).clamp(0.1, 0.9);
        true
    }

    /// `target` panelini ikiye böler, yenisi sağa ya da alta gelir.
    pub fn insert(self, target: u64, new: P, split_id: u64, stacked: bool) -> Self {
        self.insert_opt(target, &mut Some(new), split_id, stacked)
    }

    fn insert_opt(self, target: u64, new: &mut Option<P>, split_id: u64, stacked: bool) -> Self {
        match self {
            Node::Leaf(p) if p.id() == target && new.is_some() => Node::Split(Box::new(Split {
                id: split_id,
                stacked,
                ratio: 0.5,
                area: Rc::default(),
                first: Node::Leaf(p),
                second: Node::Leaf(new.take().unwrap()),
            })),
            Node::Leaf(p) => Node::Leaf(p),
            Node::Split(mut s) => {
                s.first = s.first.insert_opt(target, new, split_id, stacked);
                s.second = s.second.insert_opt(target, new, split_id, stacked);
                Node::Split(s)
            }
        }
    }

    /// Paneli çıkarır, kardeşi onun yerini doldurur. Son panel de çıktıysa `None`.
    pub fn remove(self, id: u64) -> Option<Self> {
        match self {
            Node::Leaf(p) => (p.id() != id).then_some(Node::Leaf(p)),
            Node::Split(s) => {
                let s = *s;
                match (s.first.remove(id), s.second.remove(id)) {
                    (Some(first), Some(second)) => Some(Node::Split(Box::new(Split { first, second, ..s }))),
                    (one, two) => one.or(two),
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// `from` panelinden verilen yöne bakınca ilk rastlanan panel.
pub fn neighbor(from: u64, areas: &[(u64, Bounds<Pixels>)], dir: Dir) -> Option<u64> {
    let rect = |b: &Bounds<Pixels>| {
        [b.left(), b.top(), b.right(), b.bottom()].map(f32::from)
    };
    let me = rect(&areas.iter().find(|(id, _)| *id == from)?.1);
    areas
        .iter()
        .filter(|(id, _)| *id != from)
        .filter_map(|(id, b)| {
            let o = rect(b);
            // Gidilen yöndeki boşluk ve diğer eksende ortak kenar uzunluğu.
            let (gap, shared) = match dir {
                Dir::Left => (me[0] - o[2], me[3].min(o[3]) - me[1].max(o[1])),
                Dir::Right => (o[0] - me[2], me[3].min(o[3]) - me[1].max(o[1])),
                Dir::Up => (me[1] - o[3], me[2].min(o[2]) - me[0].max(o[0])),
                Dir::Down => (o[1] - me[3], me[2].min(o[2]) - me[0].max(o[0])),
            };
            (gap >= -1. && shared > 0.).then_some((*id, gap, shared))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
        .map(|(id, ..)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    struct T(u64);
    impl HasId for T {
        fn id(&self) -> u64 {
            self.0
        }
    }

    fn ids(n: &Node<T>) -> Vec<u64> {
        n.leaves().iter().map(|t| t.0).collect()
    }

    #[test]
    fn bol_ve_kapat() {
        let n = Node::Leaf(T(1)).insert(1, T(2), 10, false).insert(2, T(3), 11, true).insert(1, T(4), 12, true);
        assert_eq!(ids(&n), [1, 4, 2, 3]);
        let n = n.remove(2).unwrap();
        assert_eq!(ids(&n), [1, 4, 3]);
        let n = n.remove(1).unwrap().remove(4).unwrap();
        assert_eq!(ids(&n), [3]);
        assert!(matches!(n, Node::Leaf(_)));
        assert!(n.remove(3).is_none());
    }

    #[test]
    fn cizgi_en_yakin_uygun_bolmede_kayar() {
        let mut n = Node::Leaf(T(1)).insert(1, T(2), 10, false).insert(2, T(3), 11, true);
        assert!(n.nudge(3, Dir::Down));
        assert!(n.split_mut(11).unwrap().ratio > 0.5);
        assert!(n.nudge(3, Dir::Left));
        assert!(n.split_mut(10).unwrap().ratio < 0.5);
        assert!(!n.nudge(1, Dir::Up));
    }

    #[test]
    fn yone_gore_komsu() {
        let b = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        // Solda tam boy 1; sağda üstte 2, altta 3.
        let a = [(1, b(0., 0., 100., 200.)), (2, b(105., 0., 100., 90.)), (3, b(105., 95., 100., 105.))];
        assert_eq!(neighbor(1, &a, Dir::Right), Some(3));
        assert_eq!(neighbor(3, &a, Dir::Left), Some(1));
        assert_eq!(neighbor(3, &a, Dir::Up), Some(2));
        assert_eq!(neighbor(2, &a, Dir::Down), Some(3));
        assert_eq!(neighbor(1, &a, Dir::Left), None);
        assert_eq!(neighbor(2, &a, Dir::Up), None);
    }
}
