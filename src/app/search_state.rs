use crate::search::FuzzySearch;

pub struct SearchState {
    pub search_query: String,
    pub fuzzy: FuzzySearch,
}
