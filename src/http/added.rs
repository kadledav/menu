//! Which meals were added lately and by which form.

use std::collections::VecDeque;

/// Far more forms than one household has open at once.
const REMEMBERED: usize = 100;

/// A meal and its revision right after it was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    pub revision: i64,
}

/// When the answer to a new meal gets lost, the form sends it again. By the
/// key of the form the app knows that the meal is already there. Kept in
/// memory only: after a restart such a form is told that the name is taken.
#[derive(Debug, Default)]
pub struct AddedMeals(VecDeque<(String, Added)>);

impl AddedMeals {
    pub fn remember(&mut self, form_key: String, added: Added) {
        self.0.retain(|(key, _)| *key != form_key);
        if self.0.len() >= REMEMBERED {
            self.0.pop_front();
        }
        self.0.push_back((form_key, added));
    }

    pub fn find(&self, form_key: &str) -> Option<Added> {
        let (_, added) = self.0.iter().find(|(key, _)| key == form_key)?;
        Some(*added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_ones_are_remembered() {
        let mut meals = AddedMeals::default();
        let added = |id| Added { id, revision: 1 };
        for id in 0..=100 {
            meals.remember(id.to_string(), added(id));
        }
        meals.remember("100".to_owned(), added(500));
        assert_eq!(meals.0.len(), REMEMBERED);
        assert_eq!(meals.find("0"), None);
        assert_eq!(meals.find("1"), Some(added(1)));
        assert_eq!(meals.find("100"), Some(added(500)));
    }
}
