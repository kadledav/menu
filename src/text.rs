//! Comparing Czech words written in different ways.

/// Lower case without diacritics and with single spaces.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' => 'o',
            'ř' | 'ŕ' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            // Combining marks: text pasted from macOS may be decomposed.
            '\u{300}'..='\u{36f}' => continue,
            other => other,
        };
        out.push(plain);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Word stems of a food name, so that "mléko" and "mléka" are the same food.
/// Only trailing vowels go: enough for the usual endings, and "maso" still
/// differs from "máslo".
pub fn stems(name: &str) -> Vec<String> {
    fold(name)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let stem = word.trim_end_matches(['a', 'e', 'i', 'o', 'u', 'y']);
            if stem.len() < 2 { word } else { stem }.to_owned()
        })
        .collect()
}

/// As many whole words from the start as fit in `limit` characters.
pub fn whole_words(text: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        used += word.chars().count() + usize::from(used > 0);
        if used > limit {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_never_cut_a_word() {
        assert_eq!(whole_words("červená  řepa vařená", 12), "červená řepa");
        assert_eq!(whole_words("červená řepa vařená", 11), "červená");
        assert_eq!(whole_words("červená", 3), "");
    }

    #[test]
    fn folds_case_diacritics_and_spaces() {
        assert_eq!(fold("  Svíčková   na SMETANĚ "), "svickova na smetane");
        assert_eq!(fold("ry\u{30c}z\u{30c}e"), "ryze");
    }

    #[test]
    fn stems_join_inflected_forms_only() {
        assert_eq!(stems("mléka"), stems("Mléko"));
        assert_eq!(stems("cibuli"), stems("cibule"));
        assert_ne!(stems("maso"), stems("máslo"));
    }
}
