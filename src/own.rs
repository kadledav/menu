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

use crate::amounts::{Amounts, at_least, covers, less};
use crate::error::AppError;
use crate::food::key_of;
use crate::ingredient::{Quantity, Unit, parse_lines};
use crate::store::{OwnItem, OwnPurchase, PANTRY_NAME_CHARS, Store};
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
    /// None when it was written on that phone and the server did not read it
    /// yet: what it is and how much is in the text then.
    #[serde(default)]
    pub amounts: Option<Amounts>,
    /// In place of the name of the line, when they differ.
    #[serde(default)]
    pub text: Option<String>,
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
        return Err(AppError::invalid("Napište, co se má koupit."));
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

/// Adds what somebody typed. It is to be bought also when the same is in the
/// basket: who typed it may not have known of that, or wants more, and it may
/// have been long ago.
pub fn add_typed(store: &Store, id: &str, text: &str, today: Date) -> Result<(), AppError> {
    let typed = read(text)?;
    store.count_own_name(&typed.key, &typed.name, today)?;
    store.add_own(&OwnItem {
        id: id.to_owned(),
        key: typed.key,
        name: typed.name,
        amounts: typed.amounts,
        is_removed: false,
        purchases: Vec::new(),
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
        is_removed: false,
        purchases: Vec::new(),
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
    items.retain(|item| item.purchases.is_empty() && ids.contains(&item.id));
    Ok(items)
}

/// Is it to be bought?
pub fn is_waiting(item: &OwnItem) -> bool {
    !item.is_removed && item.purchases.is_empty()
}

/// Is it in the basket? What somebody only had at home is not, and nobody asks
/// for it any more.
pub fn is_in_basket(item: &OwnItem) -> bool {
    item.purchases.iter().any(|purchase| !purchase.had)
}

/// Somebody bought these wishes, on a line with this key and name, as their
/// phone showed them, or `had` them at home. What was changed since keeps the
/// difference on the list; what was removed since counts as bought. When another
/// phone bought the same, both have it, and it stays bought until both take it
/// back.
pub fn tick(
    store: &Store,
    key: &str,
    name: &str,
    seen: &[Seen],
    mark: &str,
    had: bool,
) -> Result<(), AppError> {
    for wish in seen {
        let bought = match &wish.amounts {
            Some(amounts) if !key.is_empty() => Typed {
                key: key.to_owned(),
                name: name.to_owned(),
                amounts: amounts.clone(),
            },
            _ => match read(wish.text.as_deref().unwrap_or(name)) {
                Ok(typed) => typed,
                // The change that wrote it was refused for the same reason and
                // somebody was told.
                Err(AppError::Invalid(_)) => continue,
                Err(error) => return Err(error),
            },
        };
        buy(store, &wish.ids, bought, mark, had)?;
    }
    Ok(())
}

fn buy(
    store: &Store,
    ids: &[String],
    bought: Typed,
    mark: &str,
    had: bool,
) -> Result<(), AppError> {
    let items = store.own_items()?;
    let mut seen: Vec<&OwnItem> = items.iter().filter(|item| ids.contains(&item.id)).collect();
    let Some(first) = seen.first() else {
        // Somebody put it away meanwhile.
        return Ok(());
    };
    let new_id = part_id(mark, &first.id);
    if seen.iter().any(|item| !item.is_removed) {
        seen.retain(|item| !item.is_removed);
    }
    // One that somebody made a different thing of is still to be bought.
    seen.retain(|item| item.key == bought.key);
    let purchase = OwnPurchase {
        mark: mark.to_owned(),
        amounts: bought.amounts,
        had,
    };
    let (whole, more): (Vec<&OwnItem>, Vec<&OwnItem>) = seen
        .into_iter()
        .partition(|item| is_ticked(item) || covers(&purchase.amounts, &item.amounts));
    let mut left = purchase.amounts.clone();
    for item in &whole {
        store.buy_own(&item.id, &purchase)?;
        left = less(&left, &item.amounts);
    }
    // Another phone bought a part of it, which is on its own since.
    let is_part = |item: &&OwnItem| is_ticked(item) && item.key == bought.key;
    for part in items.iter().filter(is_part) {
        let is_new = !ids.contains(&part.id) && !part.amounts.is_empty();
        if is_new && covers(&left, &part.amounts) {
            store.buy_own(&part.id, &purchase)?;
            left = less(&left, &part.amounts);
        }
    }
    // Somebody wants more of it now.
    for item in more.into_iter().filter(|item| !item.is_removed) {
        store.change_own(&OwnItem {
            amounts: less(&item.amounts, &purchase.amounts),
            ..item.clone()
        })?;
    }
    if !whole.is_empty() {
        return Ok(());
    }
    store.add_own(&OwnItem {
        id: new_id,
        key: bought.key,
        name: bought.name,
        amounts: purchase.amounts.clone(),
        is_removed: false,
        purchases: vec![purchase],
    })
}

fn is_ticked(item: &OwnItem) -> bool {
    !item.purchases.is_empty()
}

/// The id of what a change bought of an item, when that is not all of it.
fn part_id(mark: &str, id: &str) -> String {
    format!("{mark} {id}")
}

/// Takes back what these changes ticked. What another one ticked too stays
/// bought, as much of it as that phone showed. Tells whether there was any.
pub fn untick(store: &Store, marks: &HashSet<String>) -> Result<bool, AppError> {
    let mut is_taken = false;
    for item in store.own_items()? {
        let (taken, left): (Vec<OwnPurchase>, Vec<OwnPurchase>) = item
            .purchases
            .iter()
            .cloned()
            .partition(|purchase| marks.contains(&purchase.mark));
        is_taken |= !taken.is_empty();
        for purchase in &taken {
            store.unbuy_own(&item.id, &purchase.mark)?;
        }
        let is_enough = |purchase: &OwnPurchase| covers(&purchase.amounts, &item.amounts);
        if taken.is_empty() || left.is_empty() || left.iter().any(is_enough) {
            continue;
        }
        let mut have = Amounts::new();
        for purchase in &left {
            store.unbuy_own(&item.id, &purchase.mark)?;
            at_least(&mut have, &purchase.amounts);
        }
        store.change_own(&OwnItem {
            amounts: less(&item.amounts, &have),
            ..item.clone()
        })?;
        store.add_own(&OwnItem {
            id: part_id(&left[0].mark, &item.id),
            amounts: have,
            purchases: left,
            ..item
        })?;
    }
    Ok(is_taken)
}

/// What was bought is at home and nobody asks for it any more.
pub fn put_away(store: &Store, ids: &HashSet<String>, today: Date) -> Result<(), AppError> {
    for item in store.own_items()? {
        if !item.purchases.is_empty() && ids.contains(&item.id) {
            for purchase in &item.purchases {
                store.note_put_away(&purchase.mark, &item.name, today)?;
            }
            store.forget_own(&item.id)?;
        }
    }
    Ok(())
}
