//! Things added to the shopping by hand: how they are read, when the same wish
//! was written twice and what becomes of them when somebody buys them.
//!
//! They stay out of what is at home: nobody plans when milk for breakfast is
//! drunk up, and a food that the app took for one at home for good would be
//! missing on the list of the next dinner. Things that are no food get no
//! further than here either.

use std::collections::HashSet;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::amounts::{Amounts, add, covers, less};
use crate::error::AppError;
use crate::food::key_of;
use crate::ingredient::{Quantity, Unit, parse_lines};
use crate::store::{OwnItem, PANTRY_NAME_CHARS, Store};
use crate::text::fold;

/// A wish, also when several phones wrote down the same.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wish {
    /// All the items it is written in.
    pub ids: Vec<String>,
    /// To be edited: "mléko 2 l".
    pub text: String,
    pub amounts: Amounts,
    #[serde(skip)]
    pub name: String,
}

/// A wish as a phone showed it when somebody ticked it.
#[derive(Debug, Clone, Deserialize)]
pub struct Seen {
    pub ids: Vec<String>,
    /// None when the phone did not know: it is as much as was written.
    #[serde(default)]
    pub amounts: Option<Amounts>,
}

/// What somebody typed: "mléko 2 l".
struct Typed {
    key: String,
    name: String,
    amounts: Amounts,
}

fn read(text: &str) -> Result<Typed, AppError> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let item = parse_lines(&line)
        .pop()
        .filter(|item| !fold(&item.name).is_empty());
    let Some(item) = item else {
        return Err(AppError::invalid("Napiš, co se má koupit."));
    };
    let key = key_of(&item.name);
    let name = match item.note {
        Some(note) => format!("{} ({note})", item.name),
        None => item.name,
    };
    if name.chars().count() > PANTRY_NAME_CHARS {
        return Err(AppError::invalid(format!(
            "Jedna věc v nákupu může mít nejvýš {PANTRY_NAME_CHARS} znaků."
        )));
    }
    let amounts = item
        .quantity
        .map(|quantity| (quantity.unit.code().to_owned(), quantity.amount));
    Ok(Typed {
        key,
        name,
        amounts: amounts.into_iter().collect(),
    })
}

/// The key of a thing as somebody typed it.
pub fn typed_key(text: &str) -> Result<String, AppError> {
    read(text).map(|typed| typed.key)
}

fn in_words(name: &str, amounts: &Amounts) -> String {
    let quantities = amounts.iter().filter_map(|(code, amount)| {
        Some(Quantity {
            amount: *amount,
            unit: Unit::from_code(code)?,
        })
    });
    let words = std::iter::once(name.to_owned()).chain(quantities.map(Quantity::typed));
    words.collect::<Vec<_>>().join(" ")
}

/// Items of one thing as wishes. The same amount written twice is one wish: two
/// people thought of the same milk.
pub fn wishes<'a>(items: impl Iterator<Item = &'a OwnItem>) -> Vec<Wish> {
    let mut wishes: Vec<Wish> = Vec::new();
    for item in items {
        match wishes.iter_mut().find(|wish| wish.amounts == item.amounts) {
            Some(same) => same.ids.push(item.id.clone()),
            None => wishes.push(Wish {
                ids: vec![item.id.clone()],
                text: in_words(&item.name, &item.amounts),
                amounts: item.amounts.clone(),
                name: item.name.clone(),
            }),
        }
    }
    wishes
}

/// What the phone that adds a thing knew then.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct Known {
    /// The number of the last change in the list it showed.
    #[serde(default)]
    pub stamp: i64,
    /// Its own changes after that one.
    #[serde(default)]
    pub sent: HashSet<String>,
}

/// Adds what somebody typed. When another phone bought the same meanwhile and
/// this one did not know, the wish is fulfilled already.
pub fn add_typed(
    store: &Store,
    id: &str,
    text: &str,
    known: &Known,
    today: Date,
) -> Result<(), AppError> {
    let typed = read(text)?;
    let mut mark = None;
    for item in store.own_items()? {
        let Some(bought) = item.mark.filter(|_| item.key == typed.key) else {
            continue;
        };
        let is_news = store
            .change_number(&bought)?
            .is_some_and(|number| number > known.stamp)
            && !known.sent.contains(&bought);
        if is_news && covers(&item.amounts, &typed.amounts) {
            mark = Some(bought);
        }
    }
    store.count_own_name(&typed.key, &typed.name, today)?;
    store.add_own(&OwnItem {
        id: id.to_owned(),
        key: typed.key,
        name: typed.name,
        amounts: typed.amounts,
        mark,
        is_removed: false,
    })
}

/// Writes a wish over. One that was bought meanwhile stays as it is; one that
/// somebody removed is back.
pub fn edit(store: &Store, ids: &[String], text: &str, today: Date) -> Result<(), AppError> {
    let typed = read(text)?;
    let mut waiting = waiting(store, ids)?.into_iter();
    let Some(first) = waiting.next() else {
        return Ok(());
    };
    if first.key != typed.key {
        store.uncount_own_name(&first.key)?;
        store.count_own_name(&typed.key, &typed.name, today)?;
    }
    store.change_own(&OwnItem {
        id: first.id,
        key: typed.key,
        name: typed.name,
        amounts: typed.amounts,
        mark: None,
        is_removed: false,
    })?;
    waiting.try_for_each(|same| store.remove_own(&same.id, today))
}

/// Takes a wish off the list. What was bought meanwhile stays.
pub fn remove(store: &Store, ids: &[String], today: Date) -> Result<(), AppError> {
    for item in waiting(store, ids)? {
        if !item.is_removed {
            store.uncount_own_name(&item.key)?;
            store.remove_own(&item.id, today)?;
        }
    }
    Ok(())
}

/// Those of the items that nobody bought, the removed ones too.
fn waiting(store: &Store, ids: &[String]) -> Result<Vec<OwnItem>, AppError> {
    let mut items = store.own_items()?;
    items.retain(|item| item.mark.is_none() && ids.contains(&item.id));
    Ok(items)
}

/// Somebody bought these wishes as their phone showed them. What was changed
/// since keeps the difference on the list; what was removed since counts as
/// bought; what another phone bought too is bought once.
pub fn tick(
    store: &Store,
    key: &str,
    name: &str,
    seen: &[Seen],
    mark: &str,
) -> Result<(), AppError> {
    let items = store.own_items()?;
    let is_waiting = |item: &&OwnItem| item.mark.is_none();
    let has = |seen: &Seen, item: &OwnItem| seen.ids.contains(&item.id);
    let mut have = Amounts::new();
    let mut bought: Vec<&Seen> = Vec::new();
    let mut known = None;
    for wish in seen {
        if let Some(item) = items.iter().filter(is_waiting).find(|item| has(wish, item)) {
            add(&mut have, wish.amounts.as_ref().unwrap_or(&item.amounts));
            bought.push(wish);
            known.get_or_insert(item.key.as_str());
        }
    }
    let Some(known) = known else {
        return Ok(());
    };
    // A phone does not know the key of what it has just added.
    let key = if key.is_empty() { known } else { key };
    let was_seen = |item: &OwnItem| bought.iter().any(|wish| has(wish, item));
    let (first, others): (Vec<&OwnItem>, Vec<&OwnItem>) = items
        .iter()
        .filter(is_waiting)
        .filter(|item| item.key == key && (was_seen(item) || !item.is_removed))
        .partition(|item| was_seen(item));
    let mut is_all = false;
    for wish in wishes(first.iter().chain(&others).copied()) {
        let same = items.iter().filter(|item| wish.ids.contains(&item.id));
        if covers(&have, &wish.amounts) {
            have = less(&have, &wish.amounts);
            is_all = true;
            for item in same {
                store.change_own(&OwnItem {
                    mark: Some(mark.to_owned()),
                    ..item.clone()
                })?;
            }
        } else if same.clone().any(was_seen) {
            // Somebody wants more of it now.
            is_all = false;
            for item in same {
                store.change_own(&OwnItem {
                    amounts: less(&wish.amounts, &have),
                    ..item.clone()
                })?;
            }
            break;
        }
    }
    if is_all {
        return Ok(());
    }
    store.add_own(&OwnItem {
        id: mark.to_owned(),
        key: key.to_owned(),
        name: name.to_owned(),
        amounts: have,
        mark: Some(mark.to_owned()),
        is_removed: false,
    })
}

/// Puts back what these changes ticked.
pub fn untick(store: &Store, marks: &HashSet<String>) -> Result<(), AppError> {
    for item in store.own_items()? {
        if item.mark.as_ref().is_some_and(|mark| marks.contains(mark)) {
            store.change_own(&OwnItem { mark: None, ..item })?;
        }
    }
    Ok(())
}

/// What was bought is at home and nobody asks for it any more.
pub fn put_away(store: &Store, ids: &HashSet<String>) -> Result<(), AppError> {
    for item in store.own_items()? {
        if item.mark.is_some() && ids.contains(&item.id) {
            store.forget_own(&item.id)?;
        }
    }
    Ok(())
}
