use std::collections::BTreeSet;

use rusqlite::Connection;
use serde_json::{Value, json};

use super::*;
use crate::changes;
use crate::food::key_of;
use crate::shopping::{self, Item};

/// Made by the server of version 0.7.0.
const OLD_NAMES: &str = include_str!("../../../tests/v0.7.0-names.sql");
const OLD_7: &str = include_str!("../../../tests/v0.7.0.sql");
const OLD_6: &str = include_str!("../../../tests/v0.6.0.sql");

/// An old database with `more` in it, opened by this version.
fn opened(dump: &str, more: &str) -> Store {
    let db = Connection::open_in_memory().expect("in-memory database");
    db.execute_batch(dump).expect("the old database");
    db.execute_batch(more).expect("more of it");
    Store::prepare(db).expect("migrated")
}

fn date(text: &str) -> Date {
    text.parse().expect("a date")
}

fn items(store: &Store) -> Vec<Item> {
    let list = shopping::list(store, date("2026-12-28"), date("2026-12-24"));
    list.expect("a list").items
}

/// "name quantity STATE", the department where it matters.
fn lines(store: &Store) -> Vec<String> {
    let line = |item: Item| {
        let state = match (item.at_home, item.had, item.bought) {
            (true, ..) => "HOME",
            (_, true, _) => "HAD",
            (.., true) => "BASKET",
            _ => "BUY",
        };
        format!(
            "{} {} {state}",
            item.name,
            item.quantity.unwrap_or_default()
        )
    };
    items(store).into_iter().map(line).collect()
}

fn send(store: &Store, change: Value) {
    let refused = changes::make(store, vec![change], date("2026-12-24")).expect("made");
    assert!(refused.is_empty(), "{refused:?}");
}

fn keys(store: &Store, table: &str, column: &str) -> BTreeSet<String> {
    let sql = format!("SELECT {column} FROM {table}");
    let mut query = store.db.prepare(&sql).expect("a query");
    let keys = query.query_map([], |row| row.get(0)).expect("keys");
    keys.collect::<Result<_, _>>().expect("keys")
}

#[test]
fn what_was_known_of_a_food_is_known_under_its_new_name() {
    let store = opened(OLD_NAMES, "");
    assert_eq!(
        lines(&store),
        [
            "balsamikový ocet  HOME",
            "brambory 1 kg BUY",
            // One food with brynza now: 200 g for a dinner and 125 g by hand.
            "bryndza 350 g BUY",
            "bryndza 250 g HOME",
            "čerstvé oregano 1 svazek BASKET",
            "čerstvý tymián 1 svazek HAD",
            "chili papričky 5× BUY",
            // They bought two of the five.
            "čili 3× BUY",
            "čili 2× BASKET",
            "hladká mouka 500 g BUY",
            "jablka 4× BUY",
            // They were one line before, and the ticked name was the other one.
            "mušle 1 kg BASKET",
            "müsli 300 g BUY",
        ]
    );
    let vinegar = &store.pantry().expect("a pantry")[0];
    assert!(vinegar.bought_for.is_none(), "it is there always");
    assert_eq!(store.placements().expect("placed")["musle"], "frozen");

    // The ways back that were there still are.
    let undo = |key: &str, mark: &str| {
        send(
            &store,
            json!({ "id": format!("undo {mark}"), "kind": "untick", "week": "2026-12-28",
                    "key": key, "marks": [mark] }),
        );
    };
    undo("musl", "t1");
    undo("oregan", "t2");
    undo("tymian", "h1");
    undo("balsamikov ocet", "a1");
    let after = lines(&store);
    for line in [
        "mušle 1 kg BUY",
        "čerstvé oregano 1 svazek BUY",
        "čerstvý tymián 1 svazek BUY",
        "balsamikový ocet  BUY",
    ] {
        assert!(after.contains(&line.to_owned()), "{line}: {after:?}");
    }
}

#[test]
fn every_stored_key_is_one_of_today() {
    for dump in [OLD_6, OLD_7, OLD_NAMES] {
        let store = opened(dump, "");
        for notes in store.notes_of_foods().expect("tables") {
            for key in keys(&store, &notes.table, "item_key") {
                assert_eq!(keys_today(&key, 9)[0], key, "{}", notes.table);
            }
        }
        for tick in store.ticks().expect("ticks") {
            assert_eq!(tick.key, key_of(&tick.name));
        }
        for food in store.pantry().expect("a pantry") {
            assert_eq!(food.food.key(), key_of(&food.name));
        }
    }
    // A table that names a food by another column would be forgotten.
    let store = Store::in_memory().expect("in-memory database");
    let sql = "SELECT t.name FROM sqlite_schema t JOIN pragma_table_info(t.name) c
               WHERE c.name LIKE '%key%' AND c.name <> 'item_key'";
    assert_eq!(
        keys(&store, &format!("({sql})"), "name"),
        ["meal", "pantry"].map(str::to_owned).into()
    );
}

/// A phone that was without a connection during the update tells what it did before.
#[test]
fn an_old_page_ticks_and_undoes_by_the_old_names() {
    let store = opened(
        OLD_NAMES,
        "DELETE FROM bought; DELETE FROM purchase; DELETE FROM had; DELETE FROM pantry;
         DELETE FROM always_home;",
    );
    let tick = |id: &str, (key, name): (&str, &str), need: Value, day: &str| {
        json!({ "id": id, "kind": "tick", "week": "2026-12-28", "key": key, "name": name,
                "need": need, "days": [day], "since": "2026-12-24", "stamp": 0 })
    };
    let first = "2026-12-28";
    send(
        &store,
        tick(
            "n1",
            ("oregan", "čerstvé oregano"),
            json!({ "svazek": 1 }),
            first,
        ),
    );
    send(
        &store,
        tick("n2", ("cil", "čili"), json!({ "ks": 2 }), first),
    );
    send(
        &store,
        tick("n3", ("musl", "mušle"), json!({ "g": 1000 }), first),
    );
    send(
        &store,
        json!({ "id": "n4", "kind": "always", "key": "balsamikov ocet",
                "name": "balsamikový ocet" }),
    );
    send(
        &store,
        json!({ "id": "n5", "kind": "place", "key": "cil", "name": "čili",
                "department": "produce" }),
    );
    let after = lines(&store);
    for line in [
        "čerstvé oregano 1 svazek BASKET",
        "čili 2× BASKET",
        "mušle 1 kg BASKET",
        "balsamikový ocet  HOME",
        "müsli 300 g BUY",
    ] {
        assert!(after.contains(&line.to_owned()), "{line}: {after:?}");
    }
    assert_eq!(store.placements().expect("placed")["chill"], "produce");

    // What the old page has in the basket goes home.
    let basket = ["oregan", "cil", "musl"].map(str::to_owned).into();
    let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
    shopping::stock_bought(&store, monday, today, &basket).expect("put away");
    let home = |store: &Store| -> BTreeSet<String> {
        let foods = store.pantry().expect("a pantry").into_iter();
        foods.map(|food| food.name).collect()
    };
    let all = ["balsamikový ocet", "mušle", "čerstvé oregano", "čili"];
    assert_eq!(home(&store), all.map(str::to_owned).into());
    // And it has to be bought after all.
    let stamp = store.last_change().expect("a number");
    send(
        &store,
        json!({ "id": "n6", "kind": "buy", "key": "oregan", "stamp": stamp }),
    );
    assert!(!home(&store).contains("čerstvé oregano"));
}

#[test]
fn of_two_rows_about_one_food_the_one_that_asks_stays() {
    // Version 0.6 took them for two foods.
    let store = opened(
        OLD_6,
        r#"INSERT INTO pantry (id, name, name_key, since, until, dinners, amounts, measured)
             VALUES (90, 'balsamikový ocet', 'balsamikov ocet', NULL, NULL, NULL, NULL, NULL),
                    (91, 'balzamikový ocet', 'balzamikov ocet', '2026-12-24', '2026-12-29', 1,
                     '{}', 0);
           INSERT INTO always_home (mark, food, was_there) VALUES ('m1', 90, 0);
           INSERT INTO bought (week, item_key, name, amounts, since, last_dinner, dinners)
             VALUES ('2027-01-04', 'cil', 'čili', '{"ks":2.0}', '2026-12-24', '2027-01-05', 1),
                    ('2027-01-04', 'chill', 'chilli', '{"ks":1.0,"g":5.0}', '2026-12-26',
                     '2027-01-07', 2);
           INSERT INTO purchase (week, item_key, mark, seen)
             VALUES ('2027-01-04', 'chill', 'm2', NULL),
                    ('2027-01-04', 'cil', 'm3', '{"key":"cil","name":"čili"}');
           INSERT INTO left_food (item_key, name, day) VALUES ('musl', 'mušle', '2026-12-24');
           INSERT INTO placement VALUES ('chill', 'spices'), ('cil', 'other');"#,
    );
    let vinegars = store.pantry().expect("a pantry").into_iter();
    let vinegars: Vec<_> = vinegars
        .filter(|food| food.food.key() == "balzamikov ocet")
        .collect();
    assert_eq!(vinegars.len(), 1);
    assert_eq!(vinegars[0].id, 91);
    assert!(vinegars[0].bought_for.is_some());
    // Taking "always" back does not take the other one away.
    assert!(store.unset_always_home("m1").expect("taken back"));
    assert!(store.pantry().expect("foods").iter().any(|it| it.id == 91));

    let ticks = store.ticks().expect("ticks").into_iter();
    let chilli: Vec<Tick> = ticks.filter(|tick| tick.key == "chill").collect();
    assert_eq!(chilli.len(), 1);
    let amounts = [("g".to_owned(), 5.0), ("ks".to_owned(), 3.0)];
    assert_eq!(chilli[0].amounts, amounts.into());
    assert_eq!(chilli[0].since, date("2026-12-24"));
    assert_eq!(chilli[0].last_dinner, Some(date("2027-01-05")));
    assert_eq!(chilli[0].dinners, Some(2));
    let purchases = store.purchases().expect("purchases").into_iter();
    let purchases: Vec<_> = purchases.filter(|it| it.key == "chill").collect();
    let marks: Vec<&str> = purchases.iter().map(|it| it.mark.as_str()).collect();
    assert_eq!(marks, ["m2", "m3"]);
    let seen = purchases[1].seen.as_ref().expect("a line");
    assert_eq!(seen["key"], "chill");
    assert_eq!(store.left_foods().expect("foods")[0].key, "musle");
    assert_eq!(store.placements().expect("placed")["chill"], "spices");
}
