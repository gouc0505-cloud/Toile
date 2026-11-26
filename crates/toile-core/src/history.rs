//! Undo/redo history of editor snapshots.

#[derive(Clone, Debug)]
pub struct History<T: Clone> {
    undo: Vec<T>,
    redo: Vec<T>,
    cap: usize,
}

impl<T: Clone> Default for History<T> {
    fn default() -> Self {
        History { undo: vec![], redo: vec![], cap: 200 }
    }
}

impl<T: Clone> History<T> {
    /// Record the state *before* a change.
    pub fn push(&mut self, before: T) {
        self.undo.push(before);
        self.redo.clear();
        if self.undo.len() > self.cap {
            self.undo.remove(0);
        }
    }
    /// Step back: returns the state to restore; `current` goes onto the redo stack.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }
    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_redo_roundtrip() {
        let mut h = History::default();
        let mut v = 1;
        h.push(v);
        v = 2;
        h.push(v);
        v = 3;
        v = h.undo(v).unwrap();
        assert_eq!(v, 2);
        v = h.undo(v).unwrap();
        assert_eq!(v, 1);
        assert!(h.undo(v).is_none());
        v = h.redo(v).unwrap();
        assert_eq!(v, 2);
        h.push(v);
        assert!(!h.can_redo(), "a new edit clears redo");
    }
}
