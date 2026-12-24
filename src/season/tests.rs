use super::*;
use crate::ingredient::parse_lines;

/// The months in which a dish of this name for four, made of these lines, is in season because
/// of the first of them; none when it does not wait for any.
fn months_of(dish: &str, lines: &str) -> Option<Vec<i8>> {
    let ingredients = parse_lines(lines);
    let written = Written {
        name: dish,
        servings: 4,
        ingredients: &ingredients,
    };
    let season = Season::of(&ingredients[0], written)?;
    let is_on = |month: &i8| season.is_on(jiff::civil::date(2027, *month, 1));
    Some((1..=12).filter(is_on).collect())
}

#[test]
fn a_dish_waits_for_what_is_fresh_only_sometimes() {
    for (line, months) in [
        ("1 kg chřestu", &[4, 5, 6][..]),
        ("zelený chřest 500 g", &[4, 5, 6]),
        ("1 svazek bílého chřestu, oloupaný", &[4, 5, 6]),
        ("8 kukuřičných klasů", &[7, 8, 9, 10]),
        ("4 klasy kukuřice", &[7, 8, 9, 10]),
        ("kukuřice v klasu 4 ks", &[7, 8, 9, 10]),
        ("4 kukuřice", &[7, 8, 9, 10]),
        ("300 g čerstvých lišek", &[6, 7, 8, 9, 10]),
        ("hřiby 400 g", &[6, 7, 8, 9, 10]),
        ("1 dýně hokkaidó", &[1, 9, 10, 11, 12]),
        ("hokkaido 800 g", &[1, 9, 10, 11, 12]),
        ("dýně 1 kg", &[1, 9, 10, 11, 12]),
        ("1 hlávka mladého zelí", &[5, 6, 7]),
        ("1 svazek medvědího česneku", &[3, 4, 5]),
        ("500 g švestek", &[8, 9, 10]),
        ("16 meruněk", &[6, 7, 8]),
        ("jahody 500 g", &[5, 6, 7]),
    ] {
        assert_eq!(months_of("Večeře", line).as_deref(), Some(months), "{line}");
    }
}

#[test]
fn what_is_sold_all_year_waits_for_nothing() {
    for line in [
        // Frozen, tinned, dried, pickled, cooked and powder.
        "500 g mražený chřest",
        "chřest (mražený) 500 g",
        "300 g mražené jahody",
        "sterilovaný chřest",
        "1 sklenice chřestu",
        "chřestová polévka v prášku",
        "1 plechovka kukuřice",
        "kukuřice 200 g",
        "1 kukuřice",
        "4 předvařené kukuřičné klasy",
        "20 g sušených hřibů",
        "hříbky, sušené",
        "nakládané hřiby",
        "sušené švestky 400 g",
        "švestková povidla 400 g",
        "meruňkový džem 400 g",
        "meruňkový kompot",
        "dýňová semínka",
        "dýňový olej",
        "dýňové pyré 400 g",
        "Zlatý klas",
        // Others of the kind.
        "máslová dýně 1 kg",
        "zelí 1 kg",
        "česnek 4 stroužky",
        "žampiony 500 g",
        "houby 500 g",
        "nové brambory 1 kg",
        "rajčata 1 kg",
        "2 cukety",
        "špenát 500 g",
        // Something else does, too.
        "500 g chřestu nebo brokolice",
        "chřest 500 g (nebo mražený hrášek)",
        "medvědí česnek na ozdobu",
        "medvědí česnek, není nutný",
    ] {
        assert_eq!(months_of("Večeře", line), None, "{line}");
    }
}

#[test]
fn fruit_counts_only_as_the_main_thing() {
    assert!(months_of("Palačinky s jahodami", "200 g jahod").is_none());
    assert!(months_of("Palačinky s jahodami", "4 jahody").is_none());
    assert!(months_of("Palačinky s jahodami", "hrst jahod").is_none());
    assert!(months_of("Ovocné knedlíky", "300 g jahod").is_some());
    // Without an amount the name of the dish tells.
    assert!(months_of("Jahodové knedlíky", "jahody").is_some());
    assert!(months_of("Knedlíky se švestkami", "švestky").is_some());
    assert!(months_of("Palačinky", "jahody").is_none());
}

#[test]
fn a_side_makes_no_season() {
    let waits = |dish: &str, lines: &str| months_of(dish, lines).is_some();
    let sides = "4 kukuřičné klasy\n1 kg brambory\n1 cibule";
    assert!(!waits("Masové kuličky s kaší", sides));
    assert!(waits("Placky s kukuřicí", sides));
    assert!(waits("Kukuřice na másle", "4 kukuřice\n1 kg brambory"));
    // The most of all vegetables, whatever the dish is called.
    assert!(waits(
        "Sumec s rýží",
        "500 g chřest\n1 cibule\n2 stroužky česnek\n320 g rýže"
    ));
    assert!(waits(
        "Pečená zelenina",
        "1 dýně hokkaidó\n3 mrkve\n1 svazek petržel"
    ));
    assert!(waits("Těstoviny", "2 svazky chřest\n400 g cuketa"));
    assert!(!waits("Těstoviny", "1 svazek chřest\n400 g cuketa"));
    assert!(!waits("Zelenina", "300 g chřest\n300 g mrkev"));
    assert!(!waits("Zelenina", "chřest\nmrkev"));
    // What is not fresh is no other vegetable.
    assert!(waits(
        "Těstoviny",
        "300 g chřest\n400 g mražený hrášek\n500 g mouka"
    ));
    assert_eq!(
        months_of("Placky s růžičkovou kapustou", "500 g růžičková kapusta"),
        Some(vec![1, 2, 10, 11, 12])
    );
    assert!(!waits(
        "Kuře se zeleninou",
        "300 g růžičková kapusta\n800 g brambory"
    ));
    assert!(!waits("Kuře s kapustou", "500 g kapusta"));
}

#[test]
fn meat_waits_for_nothing_that_is_only_served_with_it() {
    let waits = |dish: &str, lines: &str| months_of(dish, lines).is_some();
    let ribs = "4 kukuřičné klasy\n2 kg vepřová žebra\n1 cibule";
    assert!(!waits("Žebírka s kukuřicí", ribs));
    assert!(!waits("Pečená žebra s kukuřicí a bramborem", ribs));
    assert!(waits("Kukuřice se žebírky", ribs));
    // It is nowhere in the name, but there is nothing else.
    assert!(waits("Žebírka", ribs));
    assert!(!waits("Kuře na liškách", "300 g lišek\n1 kuře"));
    assert!(!waits("Kachna se švestkami", "500 g švestek\nkachna"));
    // Without meat, or with a little of it, the vegetable is the dinner.
    assert!(waits("Rizoto s chřestem", "500 g chřest\n300 g rýže"));
    assert!(waits(
        "Rizoto s chřestem",
        "500 g chřest\n100 g kuřecí prsa"
    ));
    assert!(waits("Chřest s kuřetem", "1 kg chřest\n600 g kuřecí prsa"));
}

#[test]
fn every_food_of_the_list_is_fresh_in_its_department() {
    for (name, _, season) in SEASONS {
        assert_eq!(Department::of(name), Department::Produce, "{name}");
        let found = months_of(name, &format!("{name} 2 kg"));
        assert!(found.is_some_and(|months| !months.is_empty()), "{name}");
        assert!((1..=12).contains(&season.first) && (1..=12).contains(&season.last));
    }
}

mod dinners;
