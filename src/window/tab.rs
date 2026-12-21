use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::{Settings, ViewKind};
use crate::fs_model::{FileEntry, PlaceKind, sort_and_filter_entries};

#[derive(Debug, Clone)]
pub struct TabState {
    pub id: u64,
    pub place: PlaceKind,
    pub back_stack: Vec<PlaceKind>,
    pub forward_stack: Vec<PlaceKind>,
    pub raw_entries: Vec<FileEntry>,
    pub visible_entries: Vec<FileEntry>,
    pub selected_paths: HashSet<PathBuf>,
    pub anchor_index: Option<usize>,
    pub focused_index: Option<usize>,
    pub loading: bool,
    pub error: Option<String>,
    pub load_gen: u64,
    pub search_open: bool,
    pub search_query: String,
    pub search_cancel: Option<Arc<AtomicBool>>,
    pub view_override: Option<ViewKind>,
}

impl TabState {
    pub fn new(id: u64, place: PlaceKind) -> Self {
        Self {
            id,
            place,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            raw_entries: Vec::new(),
            visible_entries: Vec::new(),
            selected_paths: HashSet::new(),
            anchor_index: None,
            focused_index: None,
            loading: true,
            error: None,
            load_gen: 0,
            search_open: false,
            search_query: String::new(),
            search_cancel: None,
            view_override: None,
        }
    }

    pub fn effective_view(&self, settings: &Settings) -> ViewKind {
        self.view_override.unwrap_or(settings.default_view)
    }

    pub fn title(&self) -> String {
        if self.search_open && !self.search_query.trim().is_empty() {
            return format!("\"{}\" — {}", self.search_query.trim(), self.place.title());
        }
        self.place.title()
    }

    pub fn cancel_search(&mut self) {
        if let Some(cancel) = self.search_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn recompute_visible(&mut self, settings: &Settings, starred: &HashSet<PathBuf>) {
        for entry in &mut self.raw_entries {
            entry.is_starred = starred.contains(&entry.path) || entry.is_macos_tagged;
        }
        let filter = if self.search_open && !self.place_supports_disk_search() {
            Some(self.search_query.as_str())
        } else {
            None
        };
        self.visible_entries = sort_and_filter_entries(
            &self.raw_entries,
            settings.show_hidden,
            filter,
            settings.sort_by,
            settings.sort_descending,
            settings.folders_first,
        );
        let valid: HashSet<&PathBuf> = self.visible_entries.iter().map(|e| &e.path).collect();
        self.selected_paths.retain(|p| valid.contains(p));
        if self.visible_entries.is_empty() {
            self.anchor_index = None;
            self.focused_index = None;
        }
    }

    pub fn place_supports_disk_search(&self) -> bool {
        matches!(self.place, PlaceKind::Directory(_))
    }

    /// Returns whether a debounced disk search for `generation` is still current and should start.
    pub fn should_run_debounced_search(&self, generation: u64, cancel: &AtomicBool) -> bool {
        self.load_gen == generation
            && self.search_open
            && self.place_supports_disk_search()
            && !self.search_query.trim().is_empty()
            && !cancel.load(Ordering::Relaxed)
    }

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        self.visible_entries
            .iter()
            .filter(|e| self.selected_paths.contains(&e.path))
            .cloned()
            .collect()
    }

    pub fn select_single(&mut self, idx: usize) {
        self.selected_paths.clear();
        if let Some(entry) = self.visible_entries.get(idx) {
            self.selected_paths.insert(entry.path.clone());
            self.anchor_index = Some(idx);
            self.focused_index = Some(idx);
        }
    }

    pub fn toggle_select(&mut self, idx: usize) {
        if let Some(entry) = self.visible_entries.get(idx) {
            if !self.selected_paths.remove(&entry.path) {
                self.selected_paths.insert(entry.path.clone());
            }
            self.anchor_index = Some(idx);
            self.focused_index = Some(idx);
        }
    }

    pub fn select_range(&mut self, idx: usize) {
        let anchor = self
            .anchor_index
            .unwrap_or(0)
            .min(self.visible_entries.len().saturating_sub(1));
        let (start, end) = if anchor <= idx {
            (anchor, idx)
        } else {
            (idx, anchor)
        };
        self.selected_paths.clear();
        for i in start..=end {
            if let Some(entry) = self.visible_entries.get(i) {
                self.selected_paths.insert(entry.path.clone());
            }
        }
        self.focused_index = Some(idx);
    }

    pub fn select_all(&mut self) {
        self.selected_paths = self
            .visible_entries
            .iter()
            .map(|e| e.path.clone())
            .collect();
        if self.visible_entries.is_empty() {
            self.anchor_index = None;
            self.focused_index = None;
        } else {
            self.anchor_index = Some(0);
            self.focused_index = Some(self.visible_entries.len() - 1);
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_paths.clear();
        self.anchor_index = None;
        self.focused_index = None;
    }
}

#[cfg(test)]
mod tests {
    use super::TabState;
    use crate::fs_model::PlaceKind;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn debounced_search_predicate_requires_current_active_directory_search() {
        let mut tab = TabState::new(1, PlaceKind::Directory(PathBuf::from("/tmp")));
        tab.search_open = true;
        tab.search_query = "report".to_string();
        tab.load_gen = 4;
        let cancel = AtomicBool::new(false);

        assert!(tab.should_run_debounced_search(4, &cancel));
        assert!(!tab.should_run_debounced_search(3, &cancel));

        cancel.store(true, Ordering::Relaxed);
        assert!(!tab.should_run_debounced_search(4, &cancel));
        cancel.store(false, Ordering::Relaxed);

        tab.search_query = "   ".to_string();
        assert!(!tab.should_run_debounced_search(4, &cancel));
        tab.search_query = "report".to_string();

        tab.search_open = false;
        assert!(!tab.should_run_debounced_search(4, &cancel));
        tab.search_open = true;

        tab.place = PlaceKind::Trash;
        assert!(!tab.should_run_debounced_search(4, &cancel));
    }
}
