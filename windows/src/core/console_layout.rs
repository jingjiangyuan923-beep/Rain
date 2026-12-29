//! Pure state machine for Rain's tabbed & optionally left/right split terminal console.
//! Mirrors `Sources/Rain/Terminal/ConsoleLayout.swift`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleSplit<T> {
    pub left_items: Vec<T>,
    pub right_items: Vec<T>,
    pub left: T,
    pub right: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleLayout<T: Clone + PartialEq> {
    items: Vec<T>,
    current: Option<T>,
    split: Option<ConsoleSplit<T>>,
}

impl<T: Clone + PartialEq> Default for ConsoleLayout<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            current: None,
            split: None,
        }
    }
}

impl<T: Clone + PartialEq> ConsoleLayout<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn current(&self) -> Option<&T> {
        self.current.as_ref()
    }

    pub fn split(&self) -> Option<&ConsoleSplit<T>> {
        self.split.as_ref()
    }

    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }

    pub fn is_visible(&self, item: &T) -> bool {
        if self.current.as_ref() == Some(item) {
            return true;
        }
        if let Some(split) = &self.split {
            return &split.left == item || &split.right == item;
        }
        false
    }

    pub fn location(&self, item: &T) -> Option<(Side, usize)> {
        if let Some(split) = &self.split {
            if let Some(i) = split.left_items.iter().position(|x| x == item) {
                return Some((Side::Left, i));
            }
            if let Some(i) = split.right_items.iter().position(|x| x == item) {
                return Some((Side::Right, i));
            }
            return None;
        }
        self.items
            .iter()
            .position(|x| x == item)
            .map(|i| (Side::Left, i))
    }

    pub fn append(&mut self, item: T) {
        if let Some(mut state) = self.split.take() {
            if self.current.as_ref() == Some(&state.left) {
                state.left_items.push(item.clone());
                state.left = item.clone();
            } else {
                state.right_items.push(item.clone());
                state.right = item.clone();
            }
            self.items = state
                .left_items
                .iter()
                .chain(state.right_items.iter())
                .cloned()
                .collect();
            self.split = Some(state);
        } else {
            self.items.push(item.clone());
        }
        self.current = Some(item);
    }

    pub fn select(&mut self, item: Option<T>) {
        if let (Some(ref target), Some(state)) = (&item, &mut self.split) {
            if state.left_items.contains(target) {
                state.left = target.clone();
            } else if state.right_items.contains(target) {
                state.right = target.clone();
            }
        }
        self.current = item;
    }

    pub fn focus_visible(&mut self, item: &T) -> bool {
        let Some(state) = &self.split else {
            return false;
        };
        if self.current.as_ref() == Some(item) {
            return false;
        }
        if &state.left == item || &state.right == item {
            self.current = Some(item.clone());
            true
        } else {
            false
        }
    }

    pub fn toggle_split<F>(&mut self, mut make_item: F)
    where
        F: FnMut() -> T,
    {
        if self.split.is_some() {
            self.split = None;
            let cur = self.current.clone();
            self.select(cur);
            return;
        }
        while self.items.len() < 2 {
            let created = make_item();
            self.append(created);
        }
        let Some(active) = self.current.clone() else {
            return;
        };
        let Some(index) = self.items.iter().position(|x| x == &active) else {
            return;
        };
        let split_at = (index + 1).min(self.items.len() - 1);
        let left_items = self.items[..split_at].to_vec();
        let right_items = self.items[split_at..].to_vec();
        let Some(left) = (if left_items.contains(&active) {
            Some(active.clone())
        } else {
            left_items.last().cloned()
        }) else {
            return;
        };
        let Some(right) = (if right_items.contains(&active) {
            Some(active.clone())
        } else {
            right_items.first().cloned()
        }) else {
            return;
        };
        self.split = Some(ConsoleSplit {
            left_items,
            right_items,
            left,
            right,
        });
        self.select(Some(active));
    }

    pub fn remove(&mut self, item: &T) -> bool {
        let Some(index) = self.items.iter().position(|x| x == item) else {
            return false;
        };
        self.items.remove(index);
        let mut next = self.current.clone();
        if let Some(mut state) = self.split.take() {
            if let Some(i) = state.left_items.iter().position(|x| x == item) {
                state.left_items.remove(i);
                if state.left_items.is_empty() {
                    next = Some(state.right);
                } else {
                    if &state.left == item {
                        let clamped = i.min(state.left_items.len() - 1);
                        state.left = state.left_items[clamped].clone();
                    }
                    if self.current.as_ref() == Some(item) {
                        next = Some(state.left.clone());
                    }
                    self.split = Some(state);
                }
            } else if let Some(i) = state.right_items.iter().position(|x| x == item) {
                state.right_items.remove(i);
                if state.right_items.is_empty() {
                    next = Some(state.left);
                } else {
                    if &state.right == item {
                        let clamped = i.min(state.right_items.len() - 1);
                        state.right = state.right_items[clamped].clone();
                    }
                    if self.current.as_ref() == Some(item) {
                        next = Some(state.right.clone());
                    }
                    self.split = Some(state);
                }
            } else {
                self.split = Some(state);
            }
        } else if self.current.as_ref() == Some(item) {
            next = if self.items.is_empty() {
                None
            } else {
                Some(self.items[index.min(self.items.len() - 1)].clone())
            };
        }
        self.select(next);
        true
    }

    pub fn reset(&mut self) {
        self.items.clear();
        self.current = None;
        self.split = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_layout_split_focus_and_collapse() {
        let mut layout = ConsoleLayout::<usize>::new();
        let mut next_id = 1usize;
        let mut make = || {
            let id = next_id;
            next_id += 1;
            id
        };

        layout.append(make()); // 1
        assert_eq!(layout.items(), &[1]);
        assert_eq!(layout.current(), Some(&1));
        assert!(!layout.is_split());

        layout.toggle_split(&mut make);
        assert!(layout.is_split());
        let split = layout.split().unwrap();
        assert_eq!(split.left_items, vec![1]);
        assert_eq!(split.right_items, vec![2]);
        assert_eq!(split.left, 1);
        assert_eq!(split.right, 2);
        assert_eq!(layout.current(), Some(&2));

        layout.append(make()); // 3
        assert_eq!(layout.split().unwrap().right_items, vec![2, 3]);
        assert_eq!(layout.split().unwrap().right, 3);
        assert_eq!(layout.current(), Some(&3));
        assert_eq!(layout.location(&3), Some((Side::Right, 1)));

        assert!(layout.focus_visible(&1));
        assert_eq!(layout.current(), Some(&1));
        assert!(!layout.focus_visible(&2));

        assert!(layout.remove(&1));
        assert!(!layout.is_split());
        assert_eq!(layout.items(), &[2, 3]);
        assert_eq!(layout.current(), Some(&3));

        assert!(layout.remove(&3));
        assert_eq!(layout.current(), Some(&2));
        assert!(layout.remove(&2));
        assert_eq!(layout.current(), None);
        assert!(layout.items().is_empty());
    }
}
