//! Tab presentation state, reuse matching, and close/dirty indicator logic.
//! Mirrors `Sources/Rain/UI/Tabs.swift`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseMark {
    Hidden,
    Dot,
    Cross,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabState {
    pub id: u64,
    pub title: String,
    pub active: bool,
    pub selected: Option<bool>,
    pub dirty: bool,
    pub title_color: Option<u32>,
    pub tooltip: Option<String>,
}

impl TabState {
    pub fn new(id: u64, title: impl Into<String>, active: bool) -> Self {
        Self {
            id,
            title: title.into(),
            active,
            selected: None,
            dirty: false,
            title_color: None,
            tooltip: None,
        }
    }

    pub fn highlighted(&self) -> bool {
        self.selected.unwrap_or(self.active)
    }

    pub fn close_mark(&self, hovered: bool) -> CloseMark {
        if hovered {
            CloseMark::Cross
        } else if self.dirty {
            CloseMark::Dot
        } else if self.highlighted() {
            CloseMark::Cross
        } else {
            CloseMark::Hidden
        }
    }

    pub fn matches_button(&self, other: &Self) -> bool {
        self.id == other.id && self.title == other.title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_reuse_and_close_mark() {
        let current = TabState::new(1, "main.rs", true);
        let mut changed = TabState::new(1, "main.rs", false);
        changed.dirty = true;
        changed.tooltip = Some("src\\main.rs".into());
        let renamed = TabState::new(1, "app.rs", true);
        let other = TabState::new(2, "main.rs", true);

        assert_ne!(current, changed);
        assert!(current.matches_button(&changed));
        assert!(!current.matches_button(&renamed));
        assert!(!current.matches_button(&other));

        let mut tab = TabState::new(1, "Rain", false);
        assert_eq!(tab.close_mark(false), CloseMark::Hidden);
        assert_eq!(tab.close_mark(true), CloseMark::Cross);
        tab.dirty = true;
        assert_eq!(tab.close_mark(false), CloseMark::Dot);
        assert_eq!(tab.close_mark(true), CloseMark::Cross);

        let mut visible = TabState::new(2, "pwsh 1", false);
        visible.selected = Some(true);
        assert!(visible.highlighted());
        assert_eq!(visible.close_mark(false), CloseMark::Cross);
    }
}
