//! What the keys of foods that an older version made mean today. They are in databases, on
//! pages that are still open and in the queues of phones without a connection.
//!
//! When the key of a name changes, either the word is spelled in two ways and belongs to
//! `SPELLED_ALSO`, or it is another food now and belongs to `TOLD_APART`. The test below
//! fails until it is in one of them, and the next schema renames what is stored:
//! `Store::rename_foods`.

use super::{Food, spelled};

/// Foods that had one key: the last schema where they did, the key they had, which one of
/// them still has, and the key of the other one.
const TOLD_APART: &[(i64, &str, &str)] = &[
    (8, "chill", "cerstv chill"),
    (8, "kurkum", "cerstv kurkum"),
    (8, "majorank", "cerstv majorank"),
    (8, "musl", "musle"),
    (8, "oregan", "cerstv oregan"),
    (8, "rozmaryn", "cerstv rozmaryn"),
    (8, "tymian", "cerstv tymian"),
];

/// In place of a schema: a page may be of any version.
pub const ANY_SCHEMA: i64 = 0;

/// The keys of all the foods that `key` meant in this schema; the one that is meant most
/// likely comes first. For a key of today that is the key itself.
pub fn keys_today(key: &str, schema: i64) -> Vec<String> {
    let is_spelled_so = |word: &str| spelled(word) == word;
    let mut all = vec![match key.split(' ').all(is_spelled_so) {
        true => key.to_owned(),
        false => key_of_words(key.split(' ').map(spelled)),
    }];
    for (_, one, other) in TOLD_APART.iter().filter(|(last, ..)| *last >= schema) {
        for known in 0..all.len() {
            let words = || all[known].split(' ');
            if words().any(|word| word == *one) {
                let others = words().filter(|word| word != one);
                all.push(key_of_words(others.chain(other.split(' '))));
            }
        }
    }
    all
}

/// The one of them that a thing of this name has.
pub fn key_today(key: &str, name: &str, schema: i64) -> String {
    let named = Food::named(name);
    let in_common = |key: &String| {
        let food = Food::from_key(key);
        named.as_ref().and_then(|named| food.words_within(named))
    };
    let mut keys = keys_today(key, schema).into_iter();
    let first = keys.next().unwrap_or_default();
    keys.fold(first, |best, other| {
        match in_common(&other) > in_common(&best) {
            true => other,
            false => best,
        }
    })
}

/// Sorted as in `Food::named`.
fn key_of_words<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let mut words: Vec<&str> = words.collect();
    words.sort_unstable();
    words.dedup();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::food::key_of;

    /// Names and the keys that version 0.7.0 made of them, by that version.
    const KEYS_0_7: &str = include_str!("../../tests/keys-0.7.0.tsv");

    #[test]
    fn a_key_of_an_older_version_leads_to_the_food_of_today() {
        let mut changed = 0;
        for line in KEYS_0_7.lines() {
            let (name, old) = line.split_once('\t').expect("a name and a key");
            let today = key_of(name);
            assert_eq!(key_today(old, name, 8), today, "{name}: {old}");
            changed += usize::from(old != today);
            // A key of today stays, whatever was meant by it before.
            assert_eq!(key_today(&today, name, 0), today, "{name}");
            assert_eq!(keys_today(&today, 0)[0], today, "{name}");
            assert_eq!(keys_today(&today, 9), [today.as_str()], "{name}");
        }
        assert!(changed > 10, "{changed}");
    }

    #[test]
    fn a_note_or_a_name_that_was_cut_does_not_change_the_food() {
        assert_eq!(
            key_today("oregan", "Čerstvé oregano (do salátu)", 8),
            "cerstv oregan"
        );
        assert_eq!(key_today("mlek", "mléko (do kávy)", 8), "mlek");
        assert_eq!(key_today("kav mlek", "mléko", 8), "kav mlek");
        assert_eq!(key_today("cil", "", 8), "chill");
        for odd in ["", "🎈 🎂"] {
            assert_eq!(key_today(odd, odd, 8), odd);
        }
        assert_eq!(
            keys_today("cil paprick", 8),
            ["chill paprick", "cerstv chill paprick"]
        );
    }
}
