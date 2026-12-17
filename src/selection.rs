//! Multiple selection shared by the Torbox and torrent lists.

use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Selection<K>(BTreeSet<K>);

impl<K> Default for Selection<K> {
    fn default() -> Self {
        Self(BTreeSet::new())
    }
}

impl<K: Ord + Clone> Selection<K> {
    pub fn contains(&self, key: &K) -> bool {
        self.0.contains(key)
    }
    pub fn toggle(&mut self, key: &K) {
        if !self.0.remove(key) {
            self.0.insert(key.clone());
        }
    }
    pub fn insert(&mut self, key: K) {
        self.0.insert(key);
    }
    /// Switch everything between two entries of the visible list, including
    /// both. The range is deselected when `to` is already selected, otherwise
    /// it is selected. Returns false when the start is no longer in the list.
    pub fn toggle_range(&mut self, visible: &[K], from: &K, to: &K) -> bool {
        let position = |key: &K| visible.iter().position(|entry| entry == key);
        let (Some(from), Some(to)) = (position(from), position(to)) else {
            return false;
        };
        let select = !self.contains(&visible[to]);
        self.set(&visible[from.min(to)..=from.max(to)], select);
        true
    }
    /// Select all visible entries, or deselect them when all are selected.
    pub fn toggle_all(&mut self, visible: &[K]) {
        let select = !visible.iter().all(|key| self.contains(key));
        self.set(visible, select);
    }
    pub fn set(&mut self, keys: &[K], select: bool) {
        for key in keys {
            if select {
                self.0.insert(key.clone());
            } else {
                self.0.remove(key);
            }
        }
    }
    pub fn retain(&mut self, keep: impl FnMut(&K) -> bool) {
        self.0.retain(keep);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
