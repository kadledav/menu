//! Changes of the shopping as phones send them, also long after they were made:
//! a shop is a place without a signal.
//!
//! Each has a name given by the phone. One that comes again, because its answer
//! got lost, is not made twice. None is refused because something else happened
//! meanwhile: what was bought is bought, and a tick is taken back only by
//! somebody who saw it. Only who takes back what is put away already is told so, and
//! who says that something is gone that was bought again.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::amounts::Amounts;
use crate::dates::monday_of;
use crate::department::Department;
use crate::error::AppError;
use crate::food::{ANY_SCHEMA, Food, key_today, keys_today};
use crate::freezer;
use crate::leftover;
use crate::meatless;
use crate::own;
use crate::shopping;
use crate::stock;
use crate::store::{PANTRY_NAME_CHARS, Store};
use crate::text::whole_words;
use crate::uncooked::{self, Onto};

/// No phone is without a connection for longer.
const REMEMBERED_DAYS: i64 = 90;
const MAX_ID_BYTES: usize = 64;
/// Longer than any line of a recipe that makes sense.
const MAX_KEY_BYTES: usize = 1000;
/// No dinner has so many kinds of meat.
const MAX_THAWED: usize = 50;

#[derive(Debug, Deserialize)]
struct Sent {
    id: String,
    #[serde(flatten)]
    change: Change,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Change {
    /// Something to buy, written by hand.
    Add {
        text: String,
    },
    Edit {
        ids: Vec<String>,
        text: String,
    },
    Remove {
        ids: Vec<String>,
    },
    /// A line was bought, or `seen` says that they had it: what the dinners need
    /// of it and what was added.
    Tick {
        week: Date,
        #[serde(flatten)]
        seen: shopping::Seen,
        #[serde(default)]
        own: Vec<own::Seen>,
    },
    /// They always have the food of this line. What was added to it by hand they
    /// have too.
    Always {
        key: String,
        name: String,
        #[serde(default)]
        own: Vec<own::Seen>,
    },
    /// Food that is at home by the list has to be bought.
    Buy {
        key: String,
        /// The number of the last change in the list on the phone.
        stamp: i64,
    },
    /// Food that the list asks for is there still, as somebody said before.
    Still {
        key: String,
        name: String,
        /// Of the dinners of the line.
        #[serde(default)]
        days: Vec<Date>,
    },
    Untick {
        week: Date,
        key: String,
        /// Of the changes somebody saw and takes back: ticks, or what they said of
        /// the food at home.
        marks: HashSet<String>,
    },
    /// From now on the food is in another department.
    Place {
        key: String,
        /// In place of the key, when the phone does not know it yet.
        #[serde(default)]
        name: String,
        department: Department,
    },
    /// The list of a week was opened from the plan.
    Open {
        week: Date,
        day: Date,
    },
    /// What became of a food that the first screen asked about.
    Left {
        key: String,
        answer: leftover::Answer,
        /// The number of the last change when it asked.
        stamp: i64,
    },
    /// A dinner of the past was not cooked after all.
    Uncooked {
        date: Date,
        meal_id: i64,
        /// The evening that gets it instead.
        #[serde(default)]
        to: Option<Date>,
        /// See `uncooked::Onto`. A page from before version 0.9 does not say it.
        #[serde(default)]
        over: Option<i64>,
    },
    /// The same taken back: it was cooked.
    Cooked {
        date: Date,
        meal_id: i64,
    },
    /// Food with these keys is out of the freezer for a dinner, or is not after all.
    Freezer {
        date: Date,
        meal_id: i64,
        keys: Vec<String>,
        out: bool,
    },
    /// Dinner is to be without meat on that evening, or may have it again.
    Meatless {
        date: Date,
        is_on: bool,
    },
}

/// A change that cannot be made, now or later.
#[derive(Debug, Serialize)]
pub struct Refused {
    pub id: String,
    pub message: String,
}

/// Makes the changes one after another. One that is refused does not stop the
/// others.
pub fn make(store: &Store, changes: Vec<Value>, today: Date) -> Result<Vec<Refused>, AppError> {
    let mut refused = Vec::new();
    for change in changes {
        let id = change["id"].as_str().unwrap_or_default().to_owned();
        let made = read(change).and_then(|sent| {
            store.atomically(|store| {
                if store.note_change(&sent.id, today)? {
                    apply(store, sent, today)
                } else {
                    Ok(())
                }
            })
        });
        match made {
            Ok(()) => {}
            // The server is to blame: the phone keeps them all and tries again.
            Err(error @ (AppError::Db(_) | AppError::Internal(_))) => return Err(error),
            Err(error) => refused.push(Refused {
                id,
                message: error.to_string(),
            }),
        }
    }
    let oldest = today.saturating_sub(REMEMBERED_DAYS.days());
    store.atomically(|store| store.forget_changes_before(oldest))?;
    Ok(refused)
}

fn read(change: Value) -> Result<Sent, AppError> {
    let unknown =
        || AppError::invalid("Jedné změně z telefonu server nerozumí, zkuste ji udělat znovu.");
    let mut sent: Sent = serde_json::from_value(change).map_err(|_| unknown())?;
    let is_short = |key: &str| key.len() <= MAX_KEY_BYTES;
    let is_sound = match &mut sent.change {
        Change::Add { .. }
        | Change::Edit { .. }
        | Change::Remove { .. }
        | Change::Open { .. }
        | Change::Uncooked { .. }
        | Change::Cooked { .. }
        | Change::Meatless { .. } => true,
        Change::Freezer { keys, .. } => {
            keys.len() <= MAX_THAWED && keys.iter().all(|key| is_short(key))
        }
        Change::Tick { seen, own, .. } => {
            seen.name = whole_words(&seen.name, PANTRY_NAME_CHARS * 2);
            keep_sound(&mut seen.need);
            own.iter_mut()
                .filter_map(|wish| wish.amounts.as_mut())
                .for_each(keep_sound);
            is_short(&seen.key)
        }
        Change::Always { key, own, .. } => {
            own.iter_mut()
                .filter_map(|wish| wish.amounts.as_mut())
                .for_each(keep_sound);
            !key.is_empty() && is_short(key)
        }
        Change::Buy { key, .. } | Change::Still { key, .. } => !key.is_empty() && is_short(key),
        Change::Untick { key, .. } | Change::Place { key, .. } | Change::Left { key, .. } => {
            is_short(key)
        }
    };
    if !is_sound || !(1..=MAX_ID_BYTES).contains(&sent.id.len()) {
        return Err(unknown());
    }
    Ok(sent)
}

fn keep_sound(amounts: &mut Amounts) {
    amounts.retain(|_, amount| *amount > 0.0 && *amount < 1e9);
}

fn apply(store: &Store, sent: Sent, today: Date) -> Result<(), AppError> {
    let id = sent.id;
    match sent.change {
        Change::Add { text } => own::add_typed(store, &id, &text, today),
        Change::Edit { ids, text } => own::edit(store, &ids, &text, today),
        Change::Remove { ids } => own::remove(store, &ids, today),
        Change::Tick {
            week,
            mut seen,
            own,
        } => {
            seen.key = key_today(&seen.key, &seen.name, ANY_SCHEMA);
            own::tick(store, &seen.key, &seen.name, &own, &id, seen.had)?;
            shopping::tick(store, monday_of(week), today, &seen, &id)?;
            // Its dinner may have been called off before the phone could tell.
            leftover::note(store, today)
        }
        Change::Always { key, name, own } => {
            let key = key_today(&key, &name, ANY_SCHEMA);
            own::tick(store, &key, &name, &own, &id, true)?;
            stock::always(store, &id, &key, &name)
        }
        Change::Buy { key, stamp } => {
            shopping::note_eaten(store, today)?;
            let pantry = store.pantry()?;
            let key = known_as(&key, |key| {
                let needed = Food::from_key(key);
                pantry.iter().any(|item| item.food.does_for(&needed))
            });
            stock::run_out(store, &id, &key, stamp, today)
        }
        Change::Still { key, name, days } => {
            shopping::note_eaten(store, today)?;
            let last = days.into_iter().max();
            let key = key_today(&key, &name, ANY_SCHEMA);
            stock::still_there(store, &id, (&key, &name), last, today)
        }
        Change::Untick { week, key, marks } => {
            shopping::note_eaten(store, today)?;
            let is_own = own::untick(store, &marks)?;
            // Only what these changes said is taken back, whichever food it was.
            let mut is_needed = false;
            for key in keys_today(&key, ANY_SCHEMA) {
                is_needed |= shopping::untick(store, monday_of(week), today, &key, &marks)?;
            }
            let mut is_home = false;
            for mark in &marks {
                is_home |=
                    stock::not_always(store, mark)? || store.take_back_at_home(mark, today)?;
            }
            if is_own || is_needed || is_home {
                return Ok(());
            }
            for mark in &marks {
                if let Some(name) = store.put_away(mark)? {
                    return Err(AppError::invalid(format!(
                        "„{name}“ už je z\u{a0}košíku uklizené. Jestli to nemáte, odeberte to \
                         v\u{a0}Doma nebo to připište znovu."
                    )));
                }
            }
            Ok(())
        }
        Change::Place {
            key,
            name,
            department,
        } => {
            let key = match key.is_empty() {
                true => own::typed_key(&name)?,
                false => key_today(&key, &name, ANY_SCHEMA),
            };
            store.place(&key, department.code())
        }
        Change::Open { week, day } => shopping::open(store, monday_of(week), day, today),
        Change::Left { key, answer, stamp } => {
            let asked = store.left_foods()?;
            let key = known_as(&key, |key| asked.iter().any(|food| food.key == key));
            leftover::answer(store, &key, answer, stamp, today)
        }
        Change::Uncooked {
            date,
            meal_id,
            to,
            over,
        } => {
            let onto = to.map(|date| Onto { date, over });
            uncooked::say(store, date, meal_id, onto, today)
        }
        Change::Meatless { date, is_on } => meatless::say(store, date, is_on, today),
        Change::Cooked { date, meal_id } => uncooked::take_back(store, date, meal_id, today),
        Change::Freezer {
            date,
            meal_id,
            keys,
            out,
        } => {
            freezer::say(store, (date, meal_id), keys, out, today)?;
            // The dinner may have been called off before the phone could tell.
            leftover::note(store, today)
        }
    }
}

/// The key of today for one that came without a name, maybe from an older page: of the foods
/// that it may mean the first one that is known.
fn known_as(key: &str, is_known: impl Fn(&str) -> bool) -> String {
    let mut keys = keys_today(key, ANY_SCHEMA);
    let known = keys.iter().position(|key| is_known(key));
    keys.swap_remove(known.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::own::put_away;
    use crate::shopping::{Item, list, stock_bought};
    use crate::store::{MealData, PlanDay, Settings, Twice, Who};

    /// A household and what its phones send, in a week from Monday 21 December
    /// 2026. It is Monday unless said otherwise.
    struct Home {
        store: Store,
        monday: Date,
        today: Date,
    }

    /// What is left on the list and what is in the basket, "name quantity".
    type Lines = (Vec<String>, Vec<String>);

    fn lines(to_buy: &[&str], basket: &[&str]) -> Lines {
        let owned = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect();
        (owned(to_buy), owned(basket))
    }

    impl Home {
        fn new() -> Self {
            let monday = "2026-12-21".parse().expect("a date");
            let store = Store::in_memory().expect("in-memory database");
            let home = Settings {
                adults: 2,
                children: 2,
                child_eats_whole: true,
            };
            store.set_settings(&home).expect("set");
            Self {
                store,
                monday,
                today: monday,
            }
        }

        fn day(&self, offset: i32) -> Date {
            self.monday + offset.days()
        }

        /// Plans a dinner for four, or none.
        fn plan(&self, offset: i32, ingredients: Option<&str>) {
            let meal_id = ingredients.map(|ingredients| {
                let count = self.store.counts().expect("counts").meals;
                let meal = MealData {
                    name: format!("Jídlo {count}"),
                    servings: 4,
                    minutes: None,
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            });
            let plan = self.store.plan().expect("a plan");
            let date = self.day(offset);
            let before = plan.iter().find(|day| day.date == date);
            let day = PlanDay {
                date,
                who: if meal_id.is_some() {
                    Who::Family
                } else {
                    Who::Nobody
                },
                meal_id,
                revision: before.map_or(0, |day| day.revision),
                portions: None,
                twice: Twice::No,
            };
            self.store.set_day(&day).expect("planned");
        }

        fn items(&self) -> Vec<Item> {
            list(&self.store, self.monday, self.today)
                .expect("a list")
                .items
        }

        fn lines(&self) -> Lines {
            let mut lines = Lines::default();
            for item in self.items().into_iter().filter(|item| !item.at_home) {
                let words = [Some(item.name), item.quantity];
                let line = words.into_iter().flatten().collect::<Vec<_>>().join(" ");
                if item.bought {
                    &mut lines.1
                } else {
                    &mut lines.0
                }
                .push(line);
            }
            lines
        }

        /// The line as a phone shows it now.
        fn shown(&self, name: &str) -> Value {
            let items = self.items().into_iter().filter(|item| !item.at_home);
            let mut found: Vec<Item> = items.filter(|item| item.name == name).collect();
            let mut shown = json!(found.remove(0));
            shown["stamp"] = json!(self.store.last_change().expect("a number"));
            shown
        }

        fn send(&self, change: Value) {
            let refused = make(&self.store, vec![change], self.today).expect("made");
            assert!(refused.is_empty(), "{refused:?}");
        }

        fn add(&self, id: &str, text: &str) {
            self.send(json!({ "id": id, "kind": "add", "text": text }));
        }

        fn put_away(&self, keys: &[&str]) {
            let keys = keys.iter().map(|key| (*key).to_owned()).collect();
            stock_bought(&self.store, self.monday, self.today, &keys).expect("moved");
            let own = self.items().into_iter().filter(|item| item.bought);
            let own = own.flat_map(|item| item.own).flat_map(|wish| wish.ids);
            put_away(&self.store, &own.collect(), self.today).expect("put away");
        }

        fn at_home(&self) -> Vec<String> {
            let foods = self.store.pantry().expect("a pantry").into_iter();
            foods.map(|food| food.name).collect()
        }
    }

    /// What a phone sends when somebody ticks the line it shows.
    fn tick(id: &str, shown: &Value) -> Value {
        json!({
            "id": id, "kind": "tick", "week": "2026-12-21", "key": shown["key"],
            "name": shown["name"], "need": shown["need"], "days": shown["days"],
            "own": shown["own"], "already": shown["already"], "stamp": shown["stamp"].as_i64().unwrap_or_default(),
        })
    }

    fn untick(id: &str, shown: &Value, marks: &[&str]) -> Value {
        json!({ "id": id, "kind": "untick", "week": "2026-12-21", "key": shown["key"], "marks": marks })
    }

    #[test]
    fn a_change_sent_again_is_not_made_twice() {
        let home = Home::new();
        home.add("a", "mléko 2 l");
        home.add("a", "mléko 2 l");
        assert_eq!(home.lines(), lines(&["mléko 2 l"], &[]));
        let bought = tick("b", &home.shown("mléko"));
        home.send(bought.clone());
        home.send(untick("c", &home.shown("mléko"), &["b"]));
        // The answer to the tick got lost; the untick is newer.
        home.send(bought);
        assert_eq!(home.lines(), lines(&["mléko 2 l"], &[]));
    }

    #[test]
    fn own_things_and_the_same_food_for_a_dinner_are_one_line() {
        let home = Home::new();
        home.plan(1, Some("500 ml mléko\n2 lžíce cukr\n125 g máslo"));
        home.add("a", "Mléka 2 l");
        home.add("b", "papírové utěrky");
        home.add("c", "máslo");
        home.add("d", "cukr 1 kg");
        home.add("e", "vejce 2x");
        assert_eq!(
            home.lines().0,
            [
                "cukr 1 kg + trochu",
                "máslo 130 g a víc",
                "mléko 2,5 l",
                "papírové utěrky",
                "vejce 2×"
            ]
        );
        // Two people thought of the same; one of them of more.
        home.add("f", "mléko 2l");
        home.add("g", "mléko 1 l");
        assert_eq!(home.shown("mléko")["quantity"], "3,5 l");

        for (at, name) in ["mléko", "papírové utěrky"].iter().enumerate() {
            home.send(tick(&format!("tick{at}"), &home.shown(name)));
        }
        assert_eq!(home.lines().1, ["mléko 3,5 l", "papírové utěrky"]);
        // Only what a dinner needs gets home; the rest just leaves the list.
        home.put_away(&["mlek"]);
        assert_eq!(home.lines().1, [""; 0]);
        assert_eq!(home.at_home(), ["mléko"]);
        let items = home.items();
        let milk: Vec<&Item> = items.iter().filter(|item| item.key == "mlek").collect();
        assert_eq!((milk.len(), milk[0].at_home), (1, true));
        // More of it is another line.
        home.add("h", "mléko");
        assert!(home.lines().0.contains(&"mléko".to_owned()));
    }

    /// The same when they have the line at home, this time only.
    fn had(id: &str, shown: &Value) -> Value {
        let mut change = tick(id, shown);
        change["had"] = true.into();
        change
    }

    fn always(id: &str, shown: &Value) -> Value {
        json!({ "id": id, "kind": "always", "key": shown["key"], "name": shown["name"], "own": shown["own"] })
    }

    #[test]
    fn what_they_have_this_time_is_not_bought_nor_put_away() {
        let mut home = Home::new();
        home.plan(1, Some("125 g máslo\n300 g rýže"));
        home.add("a", "kefír");
        home.add("b", "máslo 250 g");
        let (butter, kefir) = (home.shown("máslo"), home.shown("kefír"));
        assert_eq!(butter["quantity"], "400 g");
        assert_eq!(butter["dinner_quantity"], "130 g");
        home.send(had("c", &butter));
        home.send(had("d", &kefir));
        // Told of twice, as from a phone that did not get the answer.
        home.send(had("d", &kefir));
        let state = || {
            let items = home.items().into_iter();
            items
                .map(|item| (item.name, item.bought, item.had, item.own.len()))
                .collect::<Vec<_>>()
        };
        let line = |name: &str, had| (name.to_owned(), had, had, 0);
        // What was only added by hand is of no interest any more.
        assert_eq!(state(), [line("máslo", true), line("rýže", false)]);
        assert!(home.at_home().is_empty());
        let keys = ["masl".to_owned()].into();
        assert!(matches!(
            stock_bought(&home.store, home.monday, home.today, &keys),
            Err(AppError::Conflict(_))
        ));
        // Taken back, all of it is there again.
        home.send(untick("e", &butter, &["c"]));
        home.send(untick("f", &kefir, &["d"]));
        assert_eq!(
            home.lines(),
            lines(&["kefír", "máslo 400 g", "rýže 300 g"], &[])
        );

        // Another dinner of the week needs more than that.
        home.send(had("g", &home.shown("rýže")));
        home.plan(2, Some("200 g rýže"));
        assert_eq!(home.shown("rýže")["quantity"], "200 g");
        // One phone buys the rest: it is in the basket then, and put away.
        home.send(tick("h", &home.shown("rýže")));
        assert_eq!(home.shown("rýže")["marks"], json!(["h"]));
        home.send(untick("i", &home.shown("rýže"), &["h"]));
        assert_eq!(home.shown("rýže")["quantity"], "200 g");

        // Nobody is reminded in the next week of what was never bought.
        home.send(had("j", &home.shown("rýže")));
        home.today = home.day(8);
        let next = list(&home.store, home.day(7), home.today).expect("a list");
        assert!(next.not_put_away.is_empty(), "{:?}", next.not_put_away);
        // In the end all of it is forgotten.
        home.today = home.day(91);
        home.add("k", "mouka");
        assert!(home.store.ticks().expect("ticks").is_empty());
    }

    #[test]
    fn both_had_it_until_both_take_it_back() {
        let home = Home::new();
        home.plan(1, Some("300 g rýže"));
        let shown = home.shown("rýže");
        home.send(had("a", &shown));
        // The other phone bought it meanwhile: it is in the basket too.
        home.send(tick("b", &shown));
        let states: Vec<_> = home.items().into_iter().map(|item| item.had).collect();
        assert_eq!(states, [true, false]);
        assert_eq!(home.lines(), lines(&[], &["rýže 300 g", "rýže"]));
        home.send(untick("c", &shown, &["b"]));
        assert_eq!(home.shown("rýže")["had"], true);
        home.send(untick("d", &shown, &["a"]));
        assert_eq!(home.lines(), lines(&["rýže 300 g"], &[]));
    }

    #[test]
    fn what_they_always_have_is_never_asked_for_until_it_is_taken_back() {
        let mut home = Home::new();
        home.plan(1, Some("20 g kmín\n300 g rýže"));
        home.plan(9, Some("20 g kmín"));
        home.add("a", "kmín");
        let shown = home.shown("kmín");
        home.send(always("b", &shown));
        home.send(always("c", &shown));
        assert_eq!(home.lines(), lines(&["rýže 300 g"], &[]));
        assert_eq!(home.at_home(), ["kmín"]);
        // Two phones said so. It holds until both take it back, in any order.
        home.send(untick("d", &shown, &["b"]));
        assert_eq!(home.at_home(), ["kmín"]);
        home.send(untick("e", &shown, &["c"]));
        assert!(home.at_home().is_empty());
        assert_eq!(home.lines().0, ["kmín 20 g a víc", "rýže 300 g"]);

        // Some of it was at home for a dinner: so it is again.
        home.send(tick("f", &home.shown("kmín")));
        home.put_away(&["kmin"]);
        let before = home.store.pantry().expect("a pantry")[0].bought_for.clone();
        assert!(before.is_some());
        home.monday = home.day(7);
        let mut shown = home.shown("kmín");
        home.send(always("g", &shown));
        assert_eq!(home.lines(), lines(&[], &[]));
        assert_eq!(home.store.pantry().expect("a pantry")[0].bought_for, None);
        shown["week"] = json!(home.monday);
        home.send(untick("h", &shown, &["g"]));
        assert_eq!(home.store.pantry().expect("a pantry")[0].bought_for, before);

        // Removed from Doma meanwhile, there is nothing to take back.
        home.send(always("i", &shown));
        let food = &home.store.pantry().expect("a pantry")[0];
        home.store
            .remove_from_pantry(food.id, food.revision)
            .expect("removed");
        home.send(untick("j", &shown, &["i"]));
        assert!(home.at_home().is_empty());
    }

    #[test]
    fn nothing_is_left_of_always_and_buy_once_both_are_taken_back() {
        for is_known in [false, true] {
            for undone in [["b", "c"], ["c", "b"]] {
                let home = Home::new();
                home.plan(1, Some("20 g kmín"));
                let mut shown = home.shown("kmín");
                if is_known {
                    // Some of it was there for the dinner.
                    home.send(tick("a", &shown));
                    home.put_away(&["kmin"]);
                    home.plan(2, Some("20 g kmín"));
                    shown = home.shown("kmín");
                }
                let before = || {
                    let foods = home.store.pantry().expect("a pantry").into_iter();
                    foods.map(|food| food.bought_for).collect::<Vec<_>>()
                };
                let (was_there, lines) = (before(), home.lines());
                home.send(always("b", &shown));
                assert_eq!(before(), [None]);
                let stamp = home.store.last_change().expect("a number");
                home.send(json!({ "id": "c", "kind": "buy", "key": shown["key"], "stamp": stamp }));
                assert!(before().is_empty());
                // The other phone had no signal, so they come late and one by one.
                for (id, mark) in ["d", "e"].iter().zip(undone) {
                    home.send(untick(id, &shown, &[mark]));
                }
                assert_eq!(before(), was_there, "{undone:?}");
                assert_eq!(home.lines(), lines, "{undone:?}");
            }
        }
    }

    #[test]
    fn a_line_tells_what_of_it_is_for_tonight() {
        let mut home = Home::new();
        home.plan(0, Some("200 g rýže\n1/2 cibule\n1 mrkev"));
        home.plan(1, Some("300 g rýže\n1/2 cibule\n1 kg brambory"));
        home.add("a", "rýže 1 kg");
        home.add("b", "kefír");
        home.add("c", "brambory");
        let tonight = |name: &str| home.shown(name)["tonight"].clone();
        let of = |name: &str| {
            let tonight = tonight(name);
            let days = tonight["days"].as_array().expect("days").len();
            (
                tonight["quantity"].clone(),
                tonight["rest"]["quantity"].clone(),
                days,
            )
        };
        assert_eq!(of("rýže"), (json!("1,2 kg"), json!("300 g"), 1));
        // Nobody buys a half of an onion, so this one does for both.
        assert_eq!(of("cibule"), (json!("1×"), Value::Null, 1));
        assert_eq!(of("mrkev"), (json!("1×"), Value::Null, 1));
        // What was added has no day and is wanted now.
        assert_eq!(of("kefír"), (Value::Null, Value::Null, 0));
        assert_eq!(of("brambory"), (Value::Null, json!("1 kg"), 0));

        // Bought for tonight only: the rest stays for tomorrow.
        let mut rice = home.shown("rýže");
        for part in ["need", "days"] {
            rice[part] = rice["tonight"][part].clone();
        }
        home.send(tick("d", &rice));
        assert_eq!(home.shown("rýže")["quantity"], "300 g");
        assert!(home.shown("rýže")["tonight"].is_null());
        let mut potatoes = home.shown("brambory");
        potatoes["need"] = json!({});
        potatoes["days"] = json!([]);
        home.send(tick("e", &potatoes));
        assert_eq!(home.shown("brambory")["quantity"], "1 kg");
        // Tomorrow tomorrow's dinner is tonight's.
        home.today = home.day(1);
        let rice = home.shown("rýže");
        assert_eq!(rice["tonight"]["quantity"], "300 g");
        assert!(rice["tonight"]["rest"].is_null());
    }

    #[test]
    fn the_list_and_the_recipe_follow_the_number_of_guests() {
        let home = Home::new();
        home.plan(1, Some("400 g rýže"));
        let cook_for = |portions| {
            let day = home.store.plan().expect("a plan").remove(0);
            let day = PlanDay { portions, ..day };
            home.store.set_day(&day)
        };
        cook_for(Some(7)).expect("set");
        assert_eq!(home.lines().0, ["rýže 700 g"]);
        home.send(tick("a", &home.shown("rýže")));
        // One more guest: only the rest is to be bought.
        cook_for(Some(8)).expect("set");
        assert_eq!(home.lines(), lines(&["rýže 100 g"], &["rýže 700 g"]));
        cook_for(None).expect("set");
        assert_eq!(home.lines(), lines(&[], &["rýže 400 g"]));
        for wrong in [0, 51] {
            assert!(matches!(cook_for(Some(wrong)), Err(AppError::Invalid(_))));
        }
    }

    #[test]
    fn only_who_saw_a_tick_takes_it_back() {
        let home = Home::new();
        home.plan(1, Some("300 g rýže"));
        home.add("a", "mléko");
        for name in ["rýže", "mléko"] {
            let shown = home.shown(name);
            // Both phones buy it, the second one without a connection.
            home.send(tick(&format!("{name} 1"), &shown));
            home.send(tick(&format!("{name} 2"), &shown));
            // The second one ticked and unticked it: the first one has it.
            home.send(untick(
                &format!("{name} 3"),
                &shown,
                &[&format!("{name} 2")],
            ));
            assert!(home.lines().1.iter().any(|line| line.starts_with(name)));
            home.send(untick(
                &format!("{name} 4"),
                &shown,
                &[&format!("{name} 1")],
            ));
            assert!(!home.lines().1.iter().any(|line| line.starts_with(name)));
        }
    }

    #[test]
    fn what_two_phones_bought_stays_until_both_take_it_back() {
        for first in ["1", "2"] {
            let home = Home::new();
            home.plan(1, Some("3 mrkve"));
            home.add("a", "baterie");
            for name in ["mrkev", "baterie"] {
                let shown = home.shown(name);
                let mark = |phone: &str| format!("{name} {phone}");
                home.send(tick(&mark("1"), &shown));
                // The second phone did not hear of it yet.
                home.send(tick(&mark("2"), &shown));
                assert_eq!(home.shown(name)["marks"], json!([mark("1"), mark("2")]));
                home.send(untick(&format!("{name} back"), &shown, &[&mark(first)]));
                assert!(home.lines().1.iter().any(|line| line.starts_with(name)));
                let other = if first == "1" { "2" } else { "1" };
                assert_eq!(home.shown(name)["marks"], json!([mark(other)]));
                home.send(untick(&format!("{name} too"), &shown, &[&mark(other)]));
                assert!(home.lines().0.iter().any(|line| line.starts_with(name)));
            }
        }
    }

    #[test]
    fn what_is_at_home_for_a_later_dinner_does_not_stand_for_a_tick() {
        let home = Home::new();
        home.plan(1, Some("3 mrkve"));
        let first = home.shown("mrkev");
        home.send(tick("a", &first));
        home.send(tick("b", &first));
        // Those for the next week are bought and put away already.
        home.plan(8, Some("2 mrkve"));
        let next = home.day(7);
        let items = || list(&home.store, next, home.today).expect("a list").items;
        let mut later = tick("c", &json!(items()[0]));
        later["week"] = json!(next);
        home.send(later);
        let keys = ["mrkv".to_owned()].into();
        stock_bought(&home.store, next, home.today, &keys).expect("moved");
        home.send(untick("d", &first, &["a"]));
        assert_eq!(home.lines(), lines(&[], &["mrkev 3×"]));
        assert!(items().iter().all(|item| item.at_home));
        home.send(untick("e", &first, &["b"]));
        assert_eq!(home.lines().1, [""; 0]);
    }

    #[test]
    fn who_takes_back_what_is_put_away_is_told_so() {
        let home = Home::new();
        home.plan(1, Some("3 mrkve"));
        home.add("a", "baterie");
        let (carrots, batteries) = (home.shown("mrkev"), home.shown("baterie"));
        home.send(tick("b", &carrots));
        home.send(tick("c", &batteries));
        home.put_away(&["mrkv"]);
        for (shown, mark, name) in [(&carrots, "b", "mrkev"), (&batteries, "c", "baterie")] {
            let late = vec![untick("d", shown, &[mark])];
            let refused = make(&home.store, late, home.today).expect("made");
            assert_eq!(refused.len(), 1);
            assert!(refused[0].message.starts_with(&format!("„{name}“ už je")));
        }
        assert_eq!(home.at_home(), ["mrkev"]);
        // The other phone took it back first: that is what both of them want.
        home.add("e", "kvasnice");
        let yeast = home.shown("kvasnice");
        home.send(tick("f", &yeast));
        home.send(untick("g", &yeast, &["f"]));
        home.send(untick("h", &yeast, &["f"]));
    }

    #[test]
    fn a_part_of_a_line_is_taken_back_without_the_rest() {
        for (taken, left) in [
            (&["b"][..], lines(&["mouka 250 g"], &["mouka 300 g"])),
            (&["a"], lines(&["mouka 300 g"], &["mouka 250 g"])),
            (&["a", "b"], lines(&["mouka 550 g"], &[])),
        ] {
            let home = Home::new();
            home.plan(1, Some("300 g mouka"));
            home.send(tick("a", &home.shown("mouka")));
            home.plan(3, Some("250 g mouka"));
            let rest = home.shown("mouka");
            assert_eq!(rest["quantity"], "250 g");
            home.send(tick("b", &rest));
            assert_eq!(home.lines(), lines(&[], &["mouka 550 g"]));
            home.send(untick("c", &rest, taken));
            assert_eq!(home.lines(), left, "{taken:?}");
            // The rest again makes it whole.
            home.send(tick("d", &home.shown("mouka")));
            assert_eq!(home.lines(), lines(&[], &["mouka 550 g"]));
        }
    }

    #[test]
    fn who_bought_less_of_a_wish_has_as_much_as_they_saw() {
        for first in ["old", "new"] {
            let home = Home::new();
            home.add("a", "mléko 2 l");
            let old = home.shown("mléko");
            home.send(json!({ "id": "b", "kind": "edit", "ids": ["a"], "text": "mléko 3 l" }));
            let new = home.shown("mléko");
            let ticks = [tick("old", &old), tick("new", &new)];
            let [one, other] = ticks;
            if first == "old" {
                home.send(one);
                home.send(other);
            } else {
                home.send(other);
                home.send(one);
            }
            assert_eq!(home.lines().0, [""; 0]);
            home.send(untick("c", &new, &["new"]));
            assert_eq!(home.lines(), lines(&["mléko 1 l"], &["mléko 2 l"]));
            home.send(untick("d", &new, &["old"]));
            assert_eq!(home.lines(), lines(&["mléko 3 l"], &[]));
        }
    }

    #[test]
    fn a_wish_changed_into_another_thing_is_bought_as_that_thing() {
        // The line was of the other thing, and maybe of a dinner too.
        for with_dinner in [false, true] {
            let home = Home::new();
            if with_dinner {
                home.plan(1, Some("500 ml mléko"));
            }
            home.add("a", "mléko 1 l");
            let mut shown = home.shown("mléko");
            home.send(json!({ "id": "b", "kind": "edit", "ids": ["a"], "text": "utěrky 4 ks" }));
            shown["own"] = json!([{ "ids": ["a"], "amounts": null, "text": "utěrky 4 ks" }]);
            home.send(tick("c", &shown));
            let mut bought = vec!["utěrky 4×"];
            if with_dinner {
                bought.insert(0, "mléko 500 ml");
            }
            assert_eq!(home.lines(), lines(&[], &bought));
        }

        // Two phones made two things of it, and each bought its own.
        let home = Home::new();
        home.add("a", "mléko");
        for (id, text) in [("b", "kefír"), ("c", "tvaroh")] {
            let edit = json!({ "id": id, "kind": "edit", "ids": ["a"], "text": text });
            home.send(edit);
        }
        for (id, text) in [("d", "kefír"), ("e", "tvaroh")] {
            let own = json!([{ "ids": ["a"], "amounts": null, "text": text }]);
            home.send(tick(
                id,
                &json!({ "key": "", "name": text, "need": {}, "days": [], "own": own }),
            ));
        }
        assert_eq!(home.lines(), lines(&[], &["kefír", "tvaroh"]));
    }

    #[test]
    fn a_wish_merged_with_another_one_does_not_come_back() {
        let home = Home::new();
        home.add("a", "mléko");
        home.add("b", "mléko");
        let edit = json!({ "id": "c", "kind": "edit", "ids": ["a", "b"], "text": "mléko 3 l" });
        home.send(edit);
        let shown = json!({
            "key": "mlek", "name": "mléko 3 l", "need": {}, "days": [],
            "own": [{ "ids": ["a", "b"], "amounts": null, "text": "mléko 3 l" }]
        });
        home.send(tick("d", &shown));
        assert_eq!(home.lines(), lines(&[], &["mléko 3 l"]));
        home.send(untick("e", &shown, &["d"]));
        assert_eq!(home.lines(), lines(&["mléko 3 l"], &[]));
    }

    #[test]
    fn a_late_tick_leaves_the_rest_to_be_bought() {
        let home = Home::new();
        home.plan(1, Some("300 g mouka"));
        let shown = home.shown("mouka");
        // Somebody plans one more dinner meanwhile.
        home.plan(3, Some("250 g mouka"));
        home.send(tick("a", &shown));
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &["mouka 300 g"]));
        // The same on the other phone changes nothing.
        home.send(tick("b", &shown));
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &["mouka 300 g"]));
        // What was bought can be put away; the second dinner still needs its own.
        home.put_away(&["mouk"]);
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &[]));
        home.send(tick("c", &home.shown("mouka")));
        home.put_away(&["mouk"]);
        assert_eq!(home.lines(), lines(&[], &[]));

        // Not enough for a single dinner: only the rest of it is missing.
        home.plan(4, Some("2 cibule"));
        let shown = home.shown("cibule");
        home.plan(4, Some("3 cibule"));
        home.send(tick("d", &shown));
        assert_eq!(home.lines(), lines(&["cibule 1×"], &["cibule 2×"]));
        home.put_away(&["cibul"]);
        assert_eq!(home.lines(), lines(&["cibule 1×"], &[]));
        home.send(tick("e", &home.shown("cibule")));
        assert_eq!(home.lines(), lines(&[], &["cibule 1×"]));
        home.put_away(&["cibul"]);
        assert_eq!(home.lines(), lines(&[], &[]));
    }

    #[test]
    fn what_no_dinner_needs_any_more_is_bought_all_the_same() {
        let mut home = Home::new();
        home.plan(3, Some("1 brokolice"));
        let shown = home.shown("brokolice");
        home.plan(3, None);
        assert_eq!(home.lines(), lines(&[], &[]));
        home.send(tick("a", &shown));
        assert_eq!(home.lines().1, ["brokolice"]);
        home.put_away(&["brokolic"]);
        // It waits for another dinner.
        home.plan(5, Some("1 brokolice"));
        assert_eq!(home.lines(), lines(&[], &[]));

        // The dinner moved to another day: it is bought for that one.
        home.plan(4, Some("1 pórek"));
        let shown = home.shown("pórek");
        home.plan(4, None);
        home.plan(6, Some("1 pórek"));
        home.today = home.day(5);
        home.send(tick("b", &shown));
        assert_eq!(home.lines().1, ["pórek 1×"]);
    }

    #[test]
    fn what_the_other_phone_put_away_is_not_bought_for_another_dinner() {
        let mut home = Home::new();
        home.plan(1, Some("300 g rýže"));
        home.add("own", "rohlíky 10 ks");
        let (rice, rolls) = (home.shown("rýže"), home.shown("rohlíky"));
        home.send(tick("a", &rice));
        home.send(tick("b", &rolls));
        home.put_away(&["ryz"]);
        home.plan(3, Some("200 g rýže"));
        home.send(tick("c", &rice));
        home.send(tick("d", &rolls));
        assert_eq!(home.lines(), lines(&["rýže 200 g"], &[]));

        // Bought for Thursday, and only the day after the phone could tell.
        let shown = home.shown("rýže");
        home.today = home.day(4);
        home.plan(5, Some("200 g rýže"));
        home.send(tick("e", &shown));
        assert_eq!(home.lines(), lines(&["rýže 200 g"], &[]));
    }

    #[test]
    fn wishes_changed_while_somebody_bought_them() {
        let home = Home::new();
        for (id, text) in [
            ("a", "mléko 2 l"),
            ("b", "kečup"),
            ("c", "sýr 1 ks"),
            ("d", "džus"),
        ] {
            home.add(id, text);
        }
        let shown = ["mléko", "kečup", "sýr", "džus"].map(|name| home.shown(name));
        let edit = |id: &str, own: &str, text: &str| {
            home.send(json!({ "id": id, "kind": "edit", "ids": [own], "text": text }));
        };
        edit("e", "a", "mléko 3 l");
        home.send(json!({ "id": "f", "kind": "remove", "ids": ["b"] }));
        edit("g", "c", "tvaroh");
        for (at, shown) in shown.iter().enumerate() {
            home.send(tick(&format!("tick{at}"), shown));
        }
        assert_eq!(
            home.lines(),
            lines(
                &["mléko 1 l", "tvaroh"],
                &["džus", "kečup", "mléko 2 l", "sýr 1×"]
            )
        );
        // What is in the basket is not edited or removed from another phone.
        edit("h", "d", "džus 5 l");
        home.send(json!({ "id": "i", "kind": "remove", "ids": ["d"] }));
        assert!(home.lines().1.contains(&"džus".to_owned()));
        // One that was removed and edited is wanted.
        home.send(json!({ "id": "j", "kind": "remove", "ids": ["a"] }));
        edit("k", "a", "mléko 4 l");
        assert_eq!(home.lines().0, ["mléko 4 l", "tvaroh"]);
    }

    #[test]
    fn a_wish_that_who_bought_the_same_did_not_see_is_still_to_be_bought() {
        let home = Home::new();
        home.add("a", "mléko");
        home.send(tick("b", &home.shown("mléko")));
        // Written on a phone that knew nothing of it, maybe days later.
        home.add("c", "mléko");
        assert_eq!(home.lines(), lines(&["mléko"], &["mléko"]));

        // Or before the tick arrived.
        home.add("d", "chleba");
        let shown = home.shown("chleba");
        home.add("e", "chleba");
        home.send(tick("f", &shown));
        assert_eq!(
            home.lines(),
            lines(&["chleba", "mléko"], &["chleba", "mléko"])
        );
    }

    #[test]
    fn the_other_phone_follows_once_this_week_lacks_nothing() {
        let mut home = Home::new();
        let nearest = |home: &Home| shopping::nearest_week(&home.store, home.today).expect("one");
        let open = |home: &Home, id: &str, week: Date, day: Date| {
            home.send(json!({ "id": id, "kind": "open", "week": week, "day": day }));
        };
        // Sunday evening: tonight's dinner still misses something.
        home.today = home.day(6);
        home.plan(6, Some("1 pórek"));
        home.plan(8, Some("2 mrkve"));
        home.plan(15, Some("1 zelí"));
        assert_eq!(nearest(&home), home.monday);
        open(&home, "a", home.day(14), home.today);
        assert_eq!(nearest(&home), home.monday);
        // What was added by hand is on every list.
        home.add("b", "mléko");
        home.send(tick("c", &home.shown("pórek")));
        assert_eq!(nearest(&home), home.day(14));
        // The last one that was opened, but not one that is over, or that
        // somebody opened on another day.
        open(&home, "d", home.monday, home.today);
        open(&home, "e", home.day(-7), home.today);
        open(&home, "f", home.day(14), home.day(5));
        assert_eq!(nearest(&home), home.monday);
        // For more people the dinner lacks something again.
        open(&home, "g", home.day(14), home.today);
        home.plan(6, Some("2 pórky"));
        assert_eq!(nearest(&home), home.monday);
        home.plan(6, None);
        assert_eq!(nearest(&home), home.day(14));
        home.today = home.day(7);
        assert_eq!(nearest(&home), home.day(7));
    }

    #[test]
    fn a_thing_stays_in_the_department_somebody_put_it_to() {
        let home = Home::new();
        home.add("a", "granule");
        home.plan(1, Some("2 mrkve"));
        assert_eq!(home.shown("granule")["department"], "other");
        for (id, name, key) in [("b", "granule", "granul"), ("c", "mrkev", "mrkv")] {
            home.send(json!({ "id": id, "kind": "place", "key": key, "department": "drinks" }));
            assert_eq!(home.shown(name)["department"], "drinks");
        }
    }

    #[test]
    fn a_phone_without_a_connection_works_with_what_it_has_just_added() {
        let home = Home::new();
        home.plan(1, Some("500 ml mléko"));
        let own = json!([{ "ids": ["a"], "amounts": null }]);
        let ticked = json!({ "key": "", "name": "Mléko 2 l", "need": {}, "days": [], "own": own });
        home.add("a", "Mléko 2 l");
        home.send(tick("b", &ticked));
        assert_eq!(home.lines(), lines(&["mléko 500 ml"], &["Mléko 2 l"]));
        home.send(untick("c", &ticked, &["b"]));
        assert_eq!(home.lines(), lines(&["mléko 2,5 l"], &[]));

        home.add("d", "granule 2 ks");
        home.send(json!({
            "id": "e", "kind": "place", "key": "", "name": "granule 2 ks", "department": "household"
        }));
        assert_eq!(home.shown("granule")["department"], "household");
    }

    #[test]
    fn a_broken_change_does_not_hold_up_the_others() {
        let home = Home::new();
        let long = "a".repeat(81);
        let refused = make(
            &home.store,
            vec![
                json!({ "id": "a", "kind": "dance" }),
                json!("nonsense"),
                json!({ "id": "", "kind": "add", "text": "mléko" }),
                json!({ "id": "b", "kind": "add", "text": "  " }),
                json!({ "id": "c", "kind": "add", "text": long }),
                json!({ "id": "d", "kind": "place", "key": "mlek", "department": "moon" }),
                json!({ "id": "e", "kind": "add", "text": "mléko" }),
            ],
            home.today,
        );
        assert_eq!(refused.expect("made").len(), 6);
        assert_eq!(home.lines().0, ["mléko"]);
    }

    #[test]
    fn names_are_offered_again_unless_they_were_a_mistake() {
        let home = Home::new();
        home.add("a", "mléko 2 l");
        home.add("b", "mléko");
        home.add("c", "kefír");
        home.add("d", "rohlýky");
        home.send(json!({ "id": "e", "kind": "edit", "ids": ["d"], "text": "rohlíky" }));
        home.send(json!({ "id": "f", "kind": "remove", "ids": ["c"] }));
        let names = home.store.own_names(10).expect("names").into_iter();
        let names: Vec<String> = names.map(|(_, name)| name).collect();
        assert_eq!(names, ["mléko", "rohlíky"]);
    }

    #[test]
    fn old_changes_are_forgotten() {
        let mut home = Home::new();
        home.add("a", "mléko");
        home.send(json!({ "id": "b", "kind": "remove", "ids": ["a"] }));
        home.today = home.day(100);
        home.add("c", "chleba");
        let own = home.store.own_items().expect("items").into_iter();
        assert_eq!(own.map(|item| item.id).collect::<Vec<_>>(), ["c"]);
        assert_eq!(home.store.last_change().expect("a number"), 3);
        assert!(home.store.note_change("a", home.today).expect("noted"));
    }
}
