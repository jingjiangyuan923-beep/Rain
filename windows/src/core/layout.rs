//! Sidebar and terminal split layout state machines.
//! Mirrors `Sources/Rain/Application/WorkspaceLayout.swift`.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SidebarLayout {
    pub minimum_width: f32,
    pub preferred_width: f32,
    pub collapsed: bool,
}

impl SidebarLayout {
    pub fn new(minimum_width: f32, preferred_width: f32) -> Self {
        Self {
            minimum_width,
            preferred_width,
            collapsed: false,
        }
    }

    pub fn width(&self, available: f32) -> f32 {
        if self.collapsed {
            0.0
        } else {
            self.preferred_width.min(available.max(0.0))
        }
    }

    /// Keep the pre-drag width when snapping closed, even after intermediate moves.
    pub fn dragged(&self, x: f32, available: f32) -> Self {
        let mut result = *self;
        let threshold = if self.collapsed {
            16.0
        } else {
            self.minimum_width / 2.0
        };
        result.collapsed = x < threshold;
        if !result.collapsed {
            result.preferred_width = x.min(available).max(self.minimum_width);
        }
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalMode {
    Hidden,
    Split,
    Expanded,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerminalLayout {
    ratio: f32,
    pub mode: TerminalMode,
}

impl Default for TerminalLayout {
    fn default() -> Self {
        Self {
            ratio: 0.45,
            mode: TerminalMode::Split,
        }
    }
}

impl TerminalLayout {
    const MINIMUM_HEIGHT: f32 = 72.0;
    const TOP_SNAP: f32 = 32.0;
    const BOTTOM_SNAP: f32 = 48.0;

    pub fn height(&self, available: f32) -> f32 {
        match self.mode {
            TerminalMode::Hidden => 0.0,
            TerminalMode::Expanded => available,
            TerminalMode::Split => {
                let height = (available * self.ratio).round().max(Self::MINIMUM_HEIGHT);
                height.min((available - Self::TOP_SNAP).max(0.0))
            }
        }
    }

    /// Always start from the mouse-down layout so restoring after a snap
    /// returns to the split the user had before dragging.
    pub fn dragged(&self, delta: f32, available: f32) -> Self {
        if available <= 0.0 {
            return *self;
        }
        let target = self.height(available) + delta;
        let mut result = *self;
        if target <= Self::BOTTOM_SNAP {
            result.mode = TerminalMode::Hidden;
        } else if available - target <= Self::TOP_SNAP {
            result.mode = TerminalMode::Expanded;
        } else {
            result.mode = TerminalMode::Split;
            result.ratio = target.max(Self::MINIMUM_HEIGHT) / available;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_drag_collapses_and_restores() {
        for minimum in [155.0_f32, 260.0] {
            let start = SidebarLayout::new(minimum, minimum + 80.0);
            let narrow = start.dragged(minimum - 5.0, 500.0);
            assert_eq!(narrow.width(500.0), minimum);
            assert_eq!(start.dragged(700.0, 500.0).width(500.0), 500.0);

            let mut hidden = start.dragged(0.0, 500.0);
            assert!(hidden.collapsed);
            assert_eq!(hidden.width(500.0), 0.0);
            assert!(hidden.dragged(6.0, 500.0).collapsed);
            assert_eq!(hidden.dragged(24.0, 500.0).width(500.0), minimum);
            assert_eq!(hidden.dragged(320.0, 500.0).width(500.0), 320.0);

            hidden.collapsed = false;
            assert_eq!(hidden.width(minimum), minimum);
            assert_eq!(hidden.width(500.0), start.preferred_width);
        }
    }

    #[test]
    fn terminal_drag_expands_and_restores() {
        for span in [450.0_f32, 800.0, 1600.0] {
            let start = TerminalLayout::default().dragged(40.0, span);
            let original = start.height(span);
            let distance = span - original;
            let near_top = start.dragged(distance - 60.0, span);
            assert_eq!(near_top.mode, TerminalMode::Split);
            assert_eq!(near_top.height(span), span - 60.0);

            let mut full = start.dragged(distance - 10.0, span);
            assert_eq!(full.mode, TerminalMode::Expanded);
            assert_eq!(full.height(span), span);
            assert_eq!(full.height(span + 100.0), span + 100.0);
            assert_eq!(
                start.dragged(distance + 50.0, span).mode,
                TerminalMode::Expanded
            );

            let pulled_down = full.dragged(-150.0, span);
            assert_eq!(pulled_down.mode, TerminalMode::Split);
            assert_eq!(pulled_down.height(span), span - 150.0);
            assert_eq!(full.dragged(-span, span).height(span), 0.0);
            full.mode = TerminalMode::Split;
            assert_eq!(full.height(span), original);
        }
    }

    #[test]
    fn terminal_drag_hides_and_reopens() {
        for span in [450.0_f32, 800.0, 1600.0] {
            let start = TerminalLayout::default().dragged(40.0, span);
            let original = start.height(span);
            let small = start.dragged(90.0 - original, span);
            assert_eq!(small.mode, TerminalMode::Split);
            assert_eq!(small.height(span), 90.0);

            let mut hidden = start.dragged(20.0 - original, span);
            assert_eq!(hidden.mode, TerminalMode::Hidden);
            assert_eq!(hidden.height(span), 0.0);
            assert_eq!(hidden.height(span + 100.0), 0.0);
            assert_eq!(
                start.dragged(-original - 50.0, span).mode,
                TerminalMode::Hidden
            );
            assert_eq!(hidden.dragged(5.0, span).mode, TerminalMode::Hidden);

            let reopened = hidden.dragged(160.0, span);
            assert_eq!(reopened.mode, TerminalMode::Split);
            assert_eq!(reopened.height(span), 160.0);
            assert_eq!(hidden.dragged(span, span).mode, TerminalMode::Expanded);
            hidden.mode = TerminalMode::Split;
            assert_eq!(hidden.height(span), original);
        }
    }
}
