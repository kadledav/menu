//! A whole recipe copied from a page, taken apart into the fields of a meal. A person looks
//! at the result before it is saved.

use serde::Serialize;

use crate::food::{is_known, is_verb};
use crate::heading::{self, Part, Time, bare};
use crate::ingredient::{has_amount, is_only_amount, parse_lines};
use crate::text::fold;

/// In bytes.
const LONGEST_TEXT: usize = 60_000;
const MOST_LINES: usize = 2_000;
const LONGEST_NAME: usize = 80;
/// Nobody writes an ingredient longer than this.
const LONGEST_FOOD: usize = 90;
/// After a comma they speak of the food before it: "cibule, nakrájená nadrobno".
const ABOUT_FOOD: &[&str] = &[
    "bez", "jemne", "nadrobno", "nahrubo", "najemno", "nakladan", "nakraj", "namlet", "nasek",
    "nastrouh", "ohrat", "oloup", "podle", "pokrajen", "pokojov", "rozpust", "rozsleh", "uvaren",
    "zmekl",
];

#[derive(Debug, Default, Serialize)]
pub struct Pasted {
    pub name: Option<String>,
    pub servings: Option<u32>,
    pub minutes: Option<u32>,
    /// One on a line, with titles between them.
    pub ingredients: String,
    pub steps: String,
    /// How many foods there are among the `ingredients`.
    pub food_count: usize,
    /// Another recipe follows in the text; it is left out.
    pub is_first_only: bool,
    /// Are there both ingredients and steps in it, each on its own?
    pub is_whole: bool,
}

/// `None` when it is too long for one recipe.
pub fn read(text: &str) -> Option<Pasted> {
    if text.len() > LONGEST_TEXT || text.lines().count() > MOST_LINES {
        return None;
    }
    let mut found = Pasted::default();
    let lines = facts(&mut found, text);
    let is_part = |wanted: Part| lines.iter().any(|line| line.starts == Some(wanted));
    let (has_foods, has_steps) = (is_part(Part::Ingredients), is_part(Part::Steps));

    let mut before = Vec::new();
    let mut foods = Vec::new();
    let mut steps = Vec::new();
    let mut part = None;
    for line in lines {
        part = line.starts.or(part);
        match part {
            None => before.push(line),
            Some(Part::Ingredients) => foods.push(line),
            Some(Part::Steps) => steps.push(line),
            Some(Part::Rest) => {}
        }
    }
    before.retain(|line| !is_path(line.text));
    let is_step_there = has_steps || before.iter().any(|line| is_step(line.text));
    let is_above_foods = is_step_there && before.get(1).is_some_and(|line| has_amount(line.text));
    let is_named = before.first().is_some_and(|line| {
        let is_apart = has_foods || line.is_before_gap || (is_above_foods && is_dish(line.text));
        is_apart && could_be_name(line.text)
    });
    if is_named {
        found.name = Some(before.remove(0).text.to_owned());
    }
    if !has_foods {
        let first_step = before.iter().position(|line| is_step(line.text));
        let first_step = first_step.filter(|_| !has_steps).unwrap_or(before.len());
        steps.splice(0..0, before.split_off(first_step));
        foods = before;
    } else if !has_steps {
        let first_step = foods.iter().position(|line| is_step(line.text));
        steps = foods.split_off(first_step.unwrap_or(foods.len()));
    }
    let foods = joined_amounts(foods.iter().flat_map(|line| foods_of(line)).collect());
    let is_text = |text: &&str| !text.is_empty() && text.contains(char::is_alphabetic);
    let steps: Vec<&str> = steps.iter().map(|line| line.text).filter(is_text).collect();
    let is_marked =
        has_foods || has_steps || foods.iter().filter(|line| has_amount(line)).count() > 1;
    found.is_whole = is_marked && !foods.is_empty() && !steps.is_empty();
    found.ingredients = foods.join("\n");
    found.food_count = parse_lines(&found.ingredients).len();
    found.steps = steps.join("\n");
    Some(found)
}

struct Line<'a> {
    text: &'a str,
    /// The part of the recipe it is the title of; `text` is then only what follows it.
    starts: Option<Part>,
    is_before_gap: bool,
}

/// Notes the portions and the time, and returns the lines that say something else.
fn facts<'a>(found: &mut Pasted, text: &'a str) -> Vec<Line<'a>> {
    let mut lines: Vec<Line> = Vec::new();
    let mut parts_of_time = 0;
    let mut all = text.lines().map(bare).peekable();
    while let Some(line) = all.next() {
        if line.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.is_before_gap = true;
            }
            continue;
        }
        let is_in_steps = lines
            .iter()
            .rev()
            .find_map(|line| line.starts)
            .is_some_and(|part| part == Part::Steps);
        // A table has "Doba přípravy" and "30 minut" in cells of their own.
        let cells = all
            .peek()
            .filter(|_| !is_in_steps && !line.contains(|c: char| c.is_numeric() || c == ':'))
            .map(|next| format!("{line}: {next}"))
            .filter(|cells| heading::part(cells).is_none())
            .filter(|cells| heading::time(cells).or(served(cells)).is_some());
        let fact = cells.as_deref().unwrap_or(line);
        if cells.is_some() {
            all.next();
        }
        // "Suroviny na 2 porce: 200 g špaget, …"
        let title = fact.split_once(": ").map(|(title, _)| title);
        let servings = heading::servings(fact).or(title.and_then(heading::servings));
        found.servings = found.servings.or(servings);
        if let Some((part, rest)) = heading::part(line).filter(|_| cells.is_none()) {
            let has_foods = lines
                .iter()
                .any(|line| line.starts == Some(Part::Ingredients));
            if part == Part::Ingredients && is_in_steps && has_foods && !names_a_part(line) {
                found.is_first_only = true;
                forget_next_name(&mut lines);
                break;
            }
            let text = match rest {
                "" if part == Part::Ingredients && names_a_part(line) => line,
                _ => rest,
            };
            lines.push(Line {
                text,
                starts: Some(part),
                is_before_gap: false,
            });
            continue;
        }
        if heading::servings(fact).is_some() {
            continue;
        }
        match heading::time(fact).filter(|_| !is_in_steps) {
            Some(Time::Total(minutes)) => found.minutes = Some(minutes),
            Some(Time::Partial(minutes)) => parts_of_time += minutes,
            None => lines.push(Line {
                text: line,
                starts: None,
                is_before_gap: false,
            }),
        }
    }
    found.minutes = found
        .minutes
        .or((parts_of_time > 0).then_some(parts_of_time));
    lines
}

/// As a time, only to ask whether a line says for how many it is.
fn served(line: &str) -> Option<Time> {
    heading::servings(line).map(Time::Total)
}

/// "Suroviny na těsto" stays among the ingredients as their title.
fn names_a_part(line: &str) -> bool {
    heading::servings(line).is_none()
        && fold(line)
            .split(' ')
            .any(|word| ["na", "pro"].contains(&word))
}

/// The name of the next recipe stands under the steps of this one, after a gap.
fn forget_next_name(lines: &mut Vec<Line<'_>>) {
    if let [.., last, name] = &lines[..]
        && last.is_before_gap
        && name.starts.is_none()
        && could_be_name(name.text)
    {
        lines.pop();
    }
}

/// "Palačinky" above the foods, unlike "Cibule".
fn is_dish(line: &str) -> bool {
    line.starts_with(char::is_uppercase) && !is_known(line)
}

fn could_be_name(line: &str) -> bool {
    line.chars().count() <= LONGEST_NAME && !line.ends_with(['.', ':']) && !has_amount(line)
}

/// "Recepty » Polévky", the way to the page.
fn is_path(line: &str) -> bool {
    line.contains(['»', '›'])
}

/// A sentence or a numbered line, unlike an ingredient.
fn is_step(line: &str) -> bool {
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_numbered = number.len() < line.len()
        && number
            .strip_prefix(['.', ')'])
            .is_some_and(|rest| rest.trim_start().starts_with(char::is_alphabetic));
    let said = line.trim_end_matches(['.', '!']);
    // "Sůl a pepř." is no step, "Kuře potřete máslem." is one.
    let is_food = is_known(said) && !said.split_whitespace().any(is_verb);
    let is_sentence = said.len() < line.len() && !is_food;
    let is_noted = line.ends_with("lžíce.") || has_amount(line);
    is_numbered || (is_sentence && !is_noted) || line.chars().count() > LONGEST_FOOD
}

/// "2. 125 g másla" is the second food, not two of them.
fn without_number(line: &str) -> &str {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_numbered = (1..=2).contains(&(line.len() - rest.len()));
    let rest = rest.strip_prefix(['.', ')']).filter(|_| is_numbered);
    rest.and_then(|rest| rest.strip_prefix(' '))
        .map_or(line, str::trim_start)
}

/// The ingredients of a line: more of them when they are written as a list with commas.
fn foods_of(line: &Line<'_>) -> Vec<String> {
    let text = without_number(line.text);
    let parts: Vec<&str> = text.split(", ").collect();
    let amounts = parts.iter().filter(|part| has_amount(part)).count();
    if amounts < 2 && !(line.starts.is_some() && parts.len() > 2) {
        return match text {
            "" => Vec::new(),
            text => vec![text.to_owned()],
        };
    }
    let mut foods: Vec<String> = Vec::new();
    for part in parts {
        let folded = fold(part);
        let is_about_last = ABOUT_FOOD.iter().any(|word| folded.starts_with(word));
        match foods.last_mut().filter(|_| is_about_last) {
            Some(last) => *last = format!("{last}, {part}"),
            None => foods.push(part.trim_end_matches('.').to_owned()),
        }
    }
    foods
}

/// Tables have the amount and the name on lines of their own. Which of them goes first is
/// the same in all of a recipe.
fn joined_amounts(lines: Vec<String>) -> Vec<String> {
    let mut foods = lines.iter().filter(|line| !heading::is_title(line));
    let is_amount_first = foods.next().is_some_and(|line| is_only_amount(line));
    let mut joined: Vec<String> = Vec::new();
    let mut amount: Option<String> = None;
    for line in lines {
        if !is_only_amount(&line) {
            joined.push(match amount.take() {
                Some(amount) => format!("{amount} {line}"),
                None => line,
            });
        } else if is_amount_first {
            amount = Some(line);
        } else if let Some(name) = joined.last_mut() {
            *name = format!("{name} {line}");
        }
    }
    joined
}

#[cfg(test)]
mod tests;
