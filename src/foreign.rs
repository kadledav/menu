//! Whatever letters people type, nothing here may stop the server: a panic ends it.

use crate::heading;
use crate::ingredient::{Ingredient, parse_lines};
use crate::pasted;
use crate::spoken::spoken;

/// Letters that Czech does not have, of 2, 3 and 4 bytes.
const LETTERS: &[&str] = &["è", "ñ", "ø", "ł", "ß", "ở", "李", "𐐨"];
/// What is no letter, has another length in lower case or belongs to the letter before.
const SIGNS: &[&str] = &[
    "İ",
    "ẞ",
    "K",
    "e\u{300}",
    "\u{30c}",
    "\u{345}",
    "½",
    "’",
    "🧀",
    "1️⃣",
    "👩‍🍳",
];

/// Of 1 to 12 letters, with the sign at every place, and of nothing but the sign.
fn words(sign: &str) -> Vec<String> {
    let mut words = Vec::new();
    for length in 1..=12 {
        words.push(sign.repeat(length));
        for at in 0..length {
            let letters = "bramkorenice".chars().take(length).enumerate();
            words.push(
                letters
                    .map(|(i, c)| {
                        if i == at {
                            sign.to_owned()
                        } else {
                            c.to_string()
                        }
                    })
                    .collect(),
            );
        }
    }
    words
}

fn steps(word: &str) -> String {
    format!("Přidejte {word}. Vmíchejte {word}em a zamíchejte.\nNavrch {word}, {word}ka i mléko.")
}

/// How many foods stand under each sentence.
fn amounts(steps: &str, lines: &str) -> Vec<usize> {
    let foods: Vec<Ingredient> = parse_lines(lines).into_iter().collect();
    let names: Vec<&str> = foods.iter().map(|food| food.name.as_str()).collect();
    let spoken = spoken(steps, &names);
    spoken.iter().map(|sentence| sentence.foods.len()).collect()
}

#[test]
fn no_letter_stops_the_server() {
    for word in LETTERS.iter().chain(SIGNS).flat_map(|sign| words(sign)) {
        let steps = steps(&word);
        let foods = format!("150 g {word}\n{word} 2 ks\n1 l mléka, {word}\n{word} mouka ({word})");
        amounts(&steps, &foods);
        amounts(&steps, "100 g brambor\n1 l mléka\nmletý kořen");
        for text in [
            format!("{word}\n\nSuroviny:\n{foods}\nPostup:\n{steps}"),
            format!("{word}\n{foods}\n{steps}\n\n{word}"),
        ] {
            pasted::read(&text).expect("short enough");
        }
        for line in [
            word.clone(),
            format!("{word}:"),
            format!("{word} 20 minut"),
            format!("Suroviny na 4 {word}: {word}"),
            format!("Doba {word}: 1 h 30{word}"),
        ] {
            heading::bare(&line);
            heading::part(&line);
            heading::is_title(&line);
            heading::servings(&line);
            heading::time(&line);
        }
    }
}

#[test]
fn foreign_letters_count_as_any_other() {
    for letter in LETTERS {
        for (word, plain) in words(letter).iter().zip(words("x")) {
            let of = |word: &str| amounts(&steps(word), &format!("150 g {word}\n1 l mléka"));
            assert_eq!(of(word), of(&plain), "{word}");
            // A word that only reminds of the food silences it.
            let of = |word: &str| {
                amounts(
                    &format!("Přidejte {word}. Navrch {word}ulku."),
                    &format!("150 g {word}"),
                )
            };
            assert_eq!(of(word), of(&plain), "{word}");
        }
    }
}
