use super::App;
use crate::core::themes::{Theme, ThemeId};
use crate::search::FuzzySearch;
use rand::Rng;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    All,
    Favourites,
    Recent,
}

#[derive(Default)]
pub struct ThemeState {
    pub themes: Vec<Theme>,
    lookup: HashMap<String, usize>,
    pub(crate) visible: Vec<usize>,
    pub selected: Option<usize>,
    pub view: View,
    recent_order: Vec<String>,
    pub active: Option<ThemeId>,
}

impl App {
    pub fn selected_theme(&self) -> Option<&Theme> {
        let index = *self.theme_state.visible.get(self.theme_state.selected?)?;
        self.theme_state.themes.get(index)
    }

    pub fn visible_themes(&self) -> impl ExactSizeIterator<Item = &Theme> {
        self.theme_state
            .visible
            .iter()
            .map(|&index| &self.theme_state.themes[index])
    }

    pub fn replace_catalogue(&mut self, list: Vec<Theme>) {
        let previous = self.selected_theme().map(Theme::id);
        self.search_state.fuzzy =
            FuzzySearch::new(list.iter().map(|theme| theme.name.clone()).collect());
        self.theme_state.lookup = list
            .iter()
            .enumerate()
            .map(|(i, theme)| (theme.name.clone(), i))
            .collect();
        self.theme_state.themes = list;
        let preferred = previous.as_ref().or(self.theme_state.active.as_ref());
        let before = previous.clone();
        self.rebuild_visible(preferred.cloned(), previous, false);
        if !self.is_immersive() && before != self.selected_theme().map(Theme::id) {
            self.schedule_preview(false, false);
        }
    }

    fn rebuild_visible(
        &mut self,
        preferred: Option<ThemeId>,
        previous: Option<ThemeId>,
        query_changed: bool,
    ) {
        let state = &mut self.theme_state;
        let query = &self.search_state.search_query;
        let indices: Vec<usize> = if query.is_empty() && state.view == View::All {
            (0..state.themes.len()).collect()
        } else {
            let names = if query.is_empty() && state.view == View::Recent {
                state.recent_order.clone()
            } else {
                self.search_state.fuzzy.query(query)
            };
            names
                .iter()
                .filter_map(|name| state.lookup.get(name).copied())
                .collect()
        };
        state.visible = indices
            .into_iter()
            .filter(|&index| {
                let name = &state.themes[index].name;
                match state.view {
                    View::All => true,
                    View::Favourites => self.config.favourites.contains(name),
                    View::Recent => state.recent_order.contains(name),
                }
            })
            .collect();
        state.selected = if state.visible.is_empty() {
            None
        } else if query_changed {
            Some(0)
        } else {
            preferred
                .and_then(|id| {
                    state
                        .visible
                        .iter()
                        .position(|&i| state.themes[i].id() == id)
                })
                .or_else(|| Some(state.selected.unwrap_or(0).min(state.visible.len() - 1)))
        };
        if previous != self.selected_theme().map(Theme::id) {
            self.selection_changed();
        }
    }

    pub fn apply_search(&mut self, query: String) {
        let previous = self.selected_theme().map(Theme::id);
        self.search_state.search_query = query;
        self.rebuild_visible(None, previous, true);
    }

    pub fn select_initial_active(&mut self) {
        if let Some(active) = &self.theme_state.active {
            let row = self
                .visible_themes()
                .position(|theme| theme.id() == *active);
            if let Some(row) = row {
                self.select(row);
                self.schedule_preview(false, false);
            }
        }
    }

    pub fn toggle_view(&mut self, view: View) {
        let previous = self.selected_theme().map(Theme::id);
        self.theme_state.view = if self.theme_state.view == view {
            View::All
        } else {
            view
        };
        if self.theme_state.view == View::Recent {
            self.theme_state
                .recent_order
                .clone_from(&self.config.recent);
        }
        self.rebuild_visible(previous.clone(), previous, false);
    }

    fn select(&mut self, index: usize) {
        if self.theme_state.visible.is_empty() {
            return;
        }
        let current = Some(index.min(self.theme_state.visible.len() - 1));
        if current != self.theme_state.selected {
            self.theme_state.selected = current;
            self.selection_changed();
        }
    }

    pub fn move_by(&mut self, offset: isize) {
        self.select(
            self.theme_state
                .selected
                .unwrap_or(0)
                .saturating_add_signed(offset),
        );
    }

    pub fn move_top(&mut self) {
        self.select(0);
    }
    pub fn move_bottom(&mut self) {
        self.select(usize::MAX);
    }

    pub fn toggle_favourite(&mut self) {
        let Some(theme) = self.selected_theme() else {
            return;
        };
        let previous = Some(theme.id());
        let name = theme.name.clone();
        if !self.config.favourites.remove(&name) {
            self.config.favourites.insert(name);
        }
        self.save_config();
        self.rebuild_visible(previous.clone(), previous, false);
    }

    pub fn random_theme(&mut self) {
        if !self.theme_state.visible.is_empty() {
            self.select(rand::rng().random_range(0..self.theme_state.visible.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{dummy_themes, fixture_app};

    #[tokio::test]
    async fn removing_last_favourite_clamps_and_refresh_reapplies_query() {
        let root = tempfile::tempdir().unwrap();
        let mut app = fixture_app(&root, dummy_themes(), Default::default());
        app.config
            .favourites
            .extend(["catppuccin".into(), "tokyo-night".into()]);
        app.toggle_view(View::Favourites);
        app.move_bottom();
        app.toggle_favourite();
        assert_eq!(app.selected_theme().unwrap().name, "catppuccin");
        app.apply_search("tokyo-night".into());
        assert!(app.selected_theme().is_none());
        app.replace_catalogue(dummy_themes());
        assert!(app.selected_theme().is_none());
        app.random_theme();
        assert!(app.theme_state.selected.is_none());
        app.toggle_view(View::Favourites);
        assert_eq!(app.selected_theme().unwrap().name, "tokyo-night");
    }

    #[tokio::test]
    async fn preferences_fixture_preserves_an_unrelated_config() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let sentinel = other.path().join("config.toml");
        std::fs::write(&sentinel, "zoom_factor = 2.5\n").unwrap();
        let mut config = crate::core::config::Config::default();
        config.favourites.insert("existing".into());
        config.zoom_factor = 1.25;
        config.recent.push("earlier".into());
        config.last_applied = Some("previous".into());
        let mut app = fixture_app(&root, dummy_themes(), config.clone());
        app.toggle_favourite();
        app.change_zoom(0.25);
        app.config.push_recent("catppuccin");
        app.save_config();
        app.flush_config(true);
        let actual = crate::core::config::Config::load(&root.path().join("config.toml")).unwrap();
        config.favourites.insert("catppuccin".into());
        config.zoom_factor = 1.5;
        config.recent.insert(0, "catppuccin".into());
        assert_eq!(actual, config);
        assert_eq!(
            std::fs::read_to_string(sentinel).unwrap(),
            "zoom_factor = 2.5\n"
        );
    }
}
