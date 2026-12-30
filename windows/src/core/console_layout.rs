//! Each tab owns a split tree. Layout, PTY sizing and input use the same rectangles.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Right,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn size(w: f32, h: f32) -> Self {
        Self { x: 0., y: 0., w, h }
    }

    fn span(self, axis: Axis) -> f32 {
        match axis {
            Axis::Right => self.w,
            Axis::Down => self.h,
        }
    }

    fn slice(self, axis: Axis, start: f32, len: f32) -> Self {
        match axis {
            Axis::Right => Self {
                x: self.x + start,
                w: len,
                ..self
            },
            Axis::Down => Self {
                y: self.y + start,
                h: len,
                ..self
            },
        }
    }
}

pub const DIVIDER: f32 = 5.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider {
    pub key: u64,
    pub axis: Axis,
    pub rect: Rect,
    span: f32,
    offset: f32,
}

impl Divider {
    pub fn ratio_after_drag(self, delta: f32) -> f32 {
        (self.offset + delta) / self.span
    }
}

#[derive(Default)]
pub struct Geometry {
    pub panes: Vec<(u64, Rect)>,
    pub dividers: Vec<Divider>,
}

impl Geometry {
    pub fn pane(&self, id: u64) -> Option<Rect> {
        self.panes
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, r)| *r)
    }
}

enum Node {
    Leaf(u64),
    Split {
        key: u64,
        axis: Axis,
        ratio: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}

impl Node {
    fn contains(&self, id: u64) -> bool {
        match self {
            Self::Leaf(i) => *i == id,
            Self::Split { a, b, .. } => a.contains(id) || b.contains(id),
        }
    }

    fn collect(&self, ids: &mut Vec<u64>) {
        match self {
            Self::Leaf(i) => ids.push(*i),
            Self::Split { a, b, .. } => {
                a.collect(ids);
                b.collect(ids);
            }
        }
    }

    fn split(&mut self, id: u64, next: u64, axis: Axis) -> bool {
        match self {
            Self::Leaf(i) if *i == id => {
                *self = Self::Split {
                    key: next,
                    axis,
                    ratio: 0.5,
                    a: Box::new(Self::Leaf(id)),
                    b: Box::new(Self::Leaf(next)),
                };
                true
            }
            Self::Leaf(_) => false,
            Self::Split { a, b, .. } => a.split(id, next, axis) || b.split(id, next, axis),
        }
    }

    fn resize(&mut self, id: u64, value: f32) -> bool {
        let Self::Split {
            key, ratio, a, b, ..
        } = self
        else {
            return false;
        };
        if *key == id {
            *ratio = value.clamp(0.05, 0.95);
            true
        } else {
            a.resize(id, value) || b.resize(id, value)
        }
    }

    // Collapse only the parent of the removed pane, keeping the sibling subtree intact.
    fn remove(&mut self, id: u64) -> Option<u64> {
        let Self::Split { a, b, .. } = self else {
            return None;
        };
        let sibling = if matches!(**a, Self::Leaf(i) if i == id) {
            b
        } else if matches!(**b, Self::Leaf(i) if i == id) {
            a
        } else {
            return a.remove(id).or_else(|| b.remove(id));
        };
        *self = std::mem::replace(sibling.as_mut(), Self::Leaf(id));
        Some(self.first_pane())
    }

    fn first_pane(&self) -> u64 {
        match self {
            Self::Leaf(id) => *id,
            Self::Split { a, .. } => a.first_pane(),
        }
    }

    fn minimum(&self) -> Rect {
        match self {
            Self::Leaf(_) => Rect::size(160., 84.),
            Self::Split { axis, a, b, .. } => {
                let (u, v) = (a.minimum(), b.minimum());
                match axis {
                    Axis::Right => Rect::size(u.w + v.w + DIVIDER, u.h.max(v.h)),
                    Axis::Down => Rect::size(u.w.max(v.w), u.h + v.h + DIVIDER),
                }
            }
        }
    }

    fn layout(&self, r: Rect, out: &mut Geometry) {
        match self {
            Self::Leaf(id) => out.panes.push((*id, r)),
            Self::Split {
                key,
                axis,
                ratio,
                a,
                b,
            } => {
                let span = r.span(*axis) - DIVIDER;
                let min = a.minimum().span(*axis);
                let offset = (span * ratio)
                    .round()
                    .clamp(min, (span - b.minimum().span(*axis)).max(min));
                a.layout(r.slice(*axis, 0., offset), out);
                b.layout(r.slice(*axis, offset + DIVIDER, span - offset), out);
                out.dividers.push(Divider {
                    key: *key,
                    axis: *axis,
                    rect: r.slice(*axis, offset, DIVIDER),
                    span,
                    offset,
                });
            }
        }
    }
}

struct Tab {
    root: Node,
    active: u64,
    zoomed: bool,
    name: Option<String>,
}

#[derive(Default)]
pub struct ConsoleLayout {
    tabs: Vec<Tab>,
    selected: usize,
}

impl ConsoleLayout {
    pub fn tabs(&self) -> impl Iterator<Item = u64> + '_ {
        self.tabs.iter().map(|t| t.active)
    }
    pub fn current(&self) -> Option<&u64> {
        self.tabs.get(self.selected).map(|t| &t.active)
    }
    pub fn name(&self, id: u64) -> Option<&str> {
        self.tabs
            .iter()
            .find(|t| t.root.contains(id))?
            .name
            .as_deref()
    }
    pub fn rename(&mut self, id: u64, name: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.root.contains(id)) {
            tab.name = (!name.trim().is_empty()).then(|| name.trim().to_owned());
        }
    }
    pub fn members(&self, id: u64) -> Vec<u64> {
        let mut ids = Vec::new();
        if let Some(tab) = self.tabs.iter().find(|t| t.root.contains(id)) {
            tab.root.collect(&mut ids);
        }
        ids
    }
    pub fn append(&mut self, id: u64) {
        self.selected = self.tabs.len();
        self.tabs.push(Tab {
            root: Node::Leaf(id),
            active: id,
            zoomed: false,
            name: None,
        });
    }
    pub fn select(&mut self, id: u64) {
        if let Some((index, tab)) = self
            .tabs
            .iter_mut()
            .enumerate()
            .find(|(_, t)| t.root.contains(id))
        {
            tab.active = id;
            self.selected = index;
        }
    }
    pub fn split(&mut self, id: u64, axis: Axis) {
        if let Some(tab) = self.tabs.get_mut(self.selected) {
            tab.root.split(tab.active, id, axis);
            tab.active = id;
            tab.zoomed = false;
        } else {
            self.append(id);
        }
    }
    pub fn is_split(&self) -> bool {
        self.tabs
            .get(self.selected)
            .is_some_and(|t| matches!(t.root, Node::Split { .. }))
    }
    pub fn zoomed(&self) -> bool {
        self.tabs.get(self.selected).is_some_and(|t| t.zoomed)
    }
    pub fn toggle_zoom(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.selected) {
            tab.zoomed = matches!(tab.root, Node::Split { .. }) && !tab.zoomed;
        }
    }
    pub fn resize(&mut self, key: u64, ratio: f32) {
        if let Some(tab) = self.tabs.get_mut(self.selected) {
            tab.root.resize(key, ratio);
        }
    }
    pub fn remove(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.root.contains(id)) else {
            return;
        };
        let tab = &mut self.tabs[index];
        if matches!(tab.root, Node::Leaf(_)) {
            self.tabs.remove(index);
            if index < self.selected || self.selected == self.tabs.len() {
                self.selected = self.selected.saturating_sub(1);
            }
        } else if let Some(neighbor) = tab.root.remove(id) {
            if tab.active == id {
                tab.active = neighbor;
                tab.zoomed = false;
            }
            if matches!(tab.root, Node::Leaf(_)) {
                tab.zoomed = false;
            }
        }
    }

    pub fn geometry(&self, bounds: Rect) -> Geometry {
        let mut out = Geometry::default();
        if let Some(tab) = self.tabs.get(self.selected) {
            let min = tab.root.minimum();
            if tab.zoomed || bounds.w < min.w || bounds.h < min.h {
                out.panes.push((tab.active, bounds));
            } else {
                tab.root.layout(bounds, &mut out);
            }
        }
        out
    }

    pub fn focus(&mut self, direction: Direction, bounds: Rect) {
        let Some(tab) = self.tabs.get_mut(self.selected) else {
            return;
        };
        // Use the full tree even when zoomed or temporarily constrained by the window.
        let min = tab.root.minimum();
        let mut out = Geometry::default();
        tab.root.layout(
            Rect::size(bounds.w.max(min.w), bounds.h.max(min.h)),
            &mut out,
        );
        let Some(from) = out.pane(tab.active) else {
            return;
        };
        let mut best = None;
        let mut distance = f32::INFINITY;
        for (id, to) in out.panes {
            let dx = to.x + to.w * 0.5 - from.x - from.w * 0.5;
            let dy = to.y + to.h * 0.5 - from.y - from.h * 0.5;
            let (gap, overlap, offset) = match direction {
                Direction::Left => (
                    from.x - to.x - to.w,
                    dy.abs() < (to.h + from.h) * 0.5,
                    dy.abs(),
                ),
                Direction::Right => (
                    to.x - from.x - from.w,
                    dy.abs() < (to.h + from.h) * 0.5,
                    dy.abs(),
                ),
                Direction::Up => (
                    from.y - to.y - to.h,
                    dx.abs() < (to.w + from.w) * 0.5,
                    dx.abs(),
                ),
                Direction::Down => (
                    to.y - from.y - from.h,
                    dx.abs() < (to.w + from.w) * 0.5,
                    dx.abs(),
                ),
            };
            if (0.0..=DIVIDER + 0.5).contains(&gap) && overlap && offset < distance {
                best = Some(id);
                distance = offset;
            }
        }
        if let Some(id) = best {
            tab.active = id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rect = Rect {
        x: 0.,
        y: 0.,
        w: 805.,
        h: 405.,
    };
    fn nested() -> ConsoleLayout {
        let mut l = ConsoleLayout::default();
        l.append(1);
        l.split(2, Axis::Right);
        l.split(3, Axis::Down);
        l
    }
    #[test]
    fn tabs_keep_separate_layout_focus_name_and_zoom() {
        let mut l = nested();
        l.rename(1, "  build  ");
        l.toggle_zoom();
        l.append(4);
        l.split(5, Axis::Down);
        assert_eq!(l.tabs().collect::<Vec<_>>(), [3, 5]);
        assert_eq!(l.members(4), [4, 5]);
        assert!(!l.zoomed());
        l.select(3);
        assert_eq!(l.geometry(AREA).panes, [(3, AREA)]);
        l.focus(Direction::Up, AREA);
        assert_eq!(l.geometry(AREA).panes, [(2, AREA)]);
        assert_eq!(l.name(2), Some("build"));
        l.rename(2, " ");
        assert_eq!(l.name(3), None);
        l.toggle_zoom();
        assert_eq!(l.geometry(AREA).panes.len(), 3);
    }
    #[test]
    fn divider_drag_is_local_clamped_and_reversible() {
        let mut l = nested();
        let g = l.geometry(AREA);
        assert_eq!(
            g.pane(3),
            Some(Rect {
                x: 405.,
                y: 205.,
                w: 400.,
                h: 200.
            })
        );
        let d = g.dividers[0];
        l.resize(d.key, d.ratio_after_drag(50.));
        assert_eq!(l.geometry(AREA).pane(2).unwrap().h, 250.);
        assert_eq!(l.geometry(AREA).pane(1), g.pane(1));
        l.resize(d.key, 5.);
        assert_eq!(l.geometry(AREA).pane(3).unwrap().h, 84.);
        l.resize(d.key, 0.5);
        assert_eq!(l.geometry(AREA).panes, g.panes);
    }
    #[test]
    fn shrinking_does_not_destroy_panes_or_prevent_navigation() {
        let mut l = nested();
        let small = Rect::size(300., 100.);
        assert_eq!(l.geometry(small).panes, [(3, small)]);
        for (dir, id) in [
            (Direction::Up, 2),
            (Direction::Left, 1),
            (Direction::Right, 2),
            (Direction::Down, 3),
        ] {
            l.focus(dir, small);
            assert_eq!(l.current(), Some(&id));
        }
        assert_eq!(l.geometry(AREA).panes.len(), 3);
    }
    #[test]
    fn closing_first_pane_of_nested_split_focuses_its_sibling() {
        let mut l = nested();
        l.select(2);
        l.remove(2);
        assert_eq!(l.current(), Some(&3));
        assert_eq!(l.members(3), [1, 3]);
    }

    #[test]
    fn closing_a_background_tab_preserves_active_tab() {
        let mut l = nested();
        l.append(4);
        l.append(5);
        l.select(4);
        for id in l.members(2) {
            l.remove(id);
        }
        assert_eq!(l.tabs().collect::<Vec<_>>(), [4, 5]);
        assert_eq!(l.current(), Some(&4));
    }

    #[test]
    fn exiting_panes_collapse_only_their_parent() {
        let mut l = nested();
        l.append(4);
        l.remove(1);
        assert_eq!(l.current(), Some(&4));
        l.remove(4);
        assert_eq!(l.current(), Some(&3));
        assert_eq!(l.geometry(AREA).pane(3).unwrap().w, AREA.w);
        l.toggle_zoom();
        l.remove(3);
        assert!(!l.zoomed());
        assert_eq!(l.current(), Some(&2));
        l.remove(2);
        assert_eq!(l.current(), None);
        l.append(5);
        assert_eq!(l.current(), Some(&5));
    }
}
