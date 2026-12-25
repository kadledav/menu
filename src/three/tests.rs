use std::collections::HashSet;

use super::*;
use crate::refusal::Refusals;
use crate::store::{Editor, MealData, Traits};

/// Thursday.
const TODAY: Date = jiff::civil::date(2026, 12, 24);

struct Home(Store);

impl Home {
    fn new() -> Self {
        Self(Store::in_memory().expect("in-memory database"))
    }

    /// A meal with its group, base and protein; an empty word when nobody knows.
    fn has(&self, name: &str, [group, base, protein]: [&str; 3]) -> i64 {
        self.has_with(name, [group, base, protein], |_| ())
    }

    fn has_with(
        &self,
        name: &str,
        [group, base, protein]: [&str; 3],
        change: impl Fn(&mut MealData),
    ) -> i64 {
        let mut meal = MealData {
            name: name.to_owned(),
            servings: 2,
            minutes: Some(30),
            kids_eat: true,
            ingredients: String::new(),
            steps: String::new(),
        };
        change(&mut meal);
        let id = self.0.add_meal(&meal).expect("added");
        let word = |word: &str| (!word.is_empty()).then(|| word.to_owned());
        let traits = Traits {
            group: word(group),
            base: word(base),
            protein: word(protein),
        };
        self.0
            .set_traits(id, &traits, Editor::Import)
            .expect("traits");
        id
    }

    fn offers(&self, change: impl Fn(&mut SuggestRequest), random: f64) -> Vec<Suggestion> {
        let mut request = SuggestRequest {
            date: TODAY,
            who: Who::Family,
            max_minutes: None,
            prefer_at_home: false,
            use_up: false,
            new_dishes: false,
            exclude: HashSet::new(),
            is_meatless: None,
        };
        change(&mut request);
        offers(&self.0, &request, TODAY, || random).expect("offers")
    }

    /// The names of what is offered, for whatever chance brings.
    fn all(&self, change: impl Fn(&mut SuggestRequest)) -> Vec<Vec<String>> {
        let name = |offer: Suggestion| offer.meal.name;
        (0..20)
            .map(|step| self.offers(&change, f64::from(step) / 20.0))
            .map(|offers| offers.into_iter().map(name).collect())
            .collect()
    }

    fn refused(&self, id: i64) -> f64 {
        let refused = Refusals::in_force(&self.0, TODAY).expect("refusals");
        refused.of(id, TODAY)
    }
}

fn with(ingredients: &'static str) -> impl Fn(&mut MealData) {
    move |meal| ingredients.clone_into(&mut meal.ingredients)
}

fn at_home(home: &Home, names: &[&str]) {
    crate::stock::say(&home.0, names.iter().copied(), TODAY).expect("written down");
}

#[test]
fn the_three_differ_in_group_protein_and_base() {
    let home = Home::new();
    for name in ["Řízek", "Kuře s rýží", "Kari", "Kuřecí polévka"] {
        home.has(name, ["", "rice", "chicken"]);
    }
    home.has("Losos s rýží", ["", "rice", "fish"]);
    home.has("Losos s bramborem", ["", "potato", "fish"]);
    home.has("Guláš", ["goulash", "dumpling", "beef"]);
    for names in home.all(|_| ()) {
        let count = |words: &[&str]| {
            let has = |name: &&String| words.iter().any(|word| name.contains(word));
            names.iter().filter(has).count()
        };
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(count(&["Řízek", "Kuř", "Kari"]), 1, "{names:?}");
        assert_eq!(count(&["Losos"]), 1, "{names:?}");
    }
}

#[test]
fn a_shared_base_is_better_than_the_same_meat_and_that_better_than_two_dishes() {
    let home = Home::new();
    home.has("Řízek", ["schnitzel", "potato", "pork"]);
    home.has("Kuřecí řízek", ["schnitzel", "rice", "chicken"]);
    home.has("Pečeně", ["", "dumpling", "pork"]);
    for names in home.all(|_| ()) {
        assert_eq!(names.len(), 3, "all there is: {names:?}");
        // The one that has something in common with the others only comes as the last one.
        if names[0] == "Řízek" {
            assert_eq!(names[1], "Pečeně", "{names:?}");
        }
    }
    home.has("Brambory s tvarohem", ["", "potato", "cheese"]);
    for names in home.all(|_| ()) {
        if names[0] == "Řízek" {
            assert_eq!(names[1], "Brambory s tvarohem", "{names:?}");
        }
    }
}

#[test]
fn what_nobody_knows_anything_about_is_offered_as_well() {
    let home = Home::new();
    assert!(home.offers(|_| (), 0.5).is_empty());
    home.has("Něco", ["", "", ""]);
    assert_eq!(home.offers(|_| (), 0.5).len(), 1);
    home.has("Něco jiného", ["", "", ""]);
    home.has("A ještě něco", ["", "", ""]);
    home.has("Čtvrté", ["", "", ""]);
    for names in home.all(|_| ()) {
        let different: HashSet<&String> = names.iter().collect();
        assert_eq!(different.len(), 3, "{names:?}");
    }
}

#[test]
fn time_children_and_what_was_turned_down_hold_for_all_three() {
    let home = Home::new();
    let nobody = ["", "", ""];
    home.has_with("Dlouhé", nobody, |meal| meal.minutes = Some(50));
    home.has_with("Pálivé", nobody, |meal| meal.kids_eat = false);
    let refused = home.has("Odmítnuté", nobody);
    home.has("První", nobody);
    home.has("Druhé", nobody);
    let ask = |request: &mut SuggestRequest| {
        request.max_minutes = Some(30);
        request.exclude = HashSet::from([refused]);
    };
    for mut names in home.all(ask) {
        names.sort();
        assert_eq!(names, ["Druhé", "První"]);
    }
}

#[test]
fn what_is_at_home_goes_before_a_change_of_meat() {
    let home = Home::new();
    let chicken = ["", "", "chicken"];
    home.has_with("Kuře na másle", chicken, with("kuře\nmrkev\nrýže\nhrášek"));
    home.has_with("Kuře se zelím", chicken, with("kuře\nzelí"));
    home.has_with("Losos", ["", "", "fish"], with("losos\ncitron\nrýže\nkopr"));
    home.has_with(
        "Sýrový talíř",
        ["", "", "cheese"],
        with("sýr\nmrkev\nrýže\nhrášek"),
    );
    at_home(&home, &["kuře", "mrkev", "rýže", "hrášek", "zelí"]);
    for names in home.all(|request| request.prefer_at_home = true) {
        // Three of four are close enough to all of them, one of four is not even offered.
        assert!(names.contains(&"Sýrový talíř".to_owned()), "{names:?}");
        assert!(!names.contains(&"Losos".to_owned()), "{names:?}");
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(names[1], "Sýrový talíř", "{names:?}");
    }
    at_home(&home, &["citron", "kopr"]);
    home.has_with(
        "Tvaroh",
        ["", "", "curd"],
        with("tvaroh\nmed\nmák\nhrášek\nrýže"),
    );
    // Two of five would mean a shopping, so another chicken goes first.
    for names in home.all(|request| request.prefer_at_home = true) {
        assert!(!names.contains(&"Tvaroh".to_owned()), "{names:?}");
    }
}

#[test]
fn food_to_be_used_up_goes_before_a_change_of_meat() {
    let home = Home::new();
    let chicken = ["", "", "chicken"];
    for name in ["Kari", "Řízek", "Rizoto"] {
        home.has_with(name, chicken, with("kuře"));
    }
    home.has("Losos", ["", "", "fish"]);
    at_home(&home, &["kuře"]);
    let food = home.0.pantry().expect("pantry")[0].id;
    home.0.mark_in_pantry(food, true, false).expect("marked");
    for mut names in home.all(|request| request.use_up = true) {
        names.sort();
        assert_eq!(names, ["Kari", "Rizoto", "Řízek"]);
    }
}

#[test]
fn at_most_one_is_new_and_only_when_it_is_welcome() {
    let home = Home::new();
    for name in ["První", "Druhé", "Třetí", "Čtvrté"] {
        home.has(name, ["", "", ""]);
    }
    for name in ["Nové", "Novější"] {
        let id = home.has(name, ["", "", ""]);
        home.0.make_tip(id).expect("a tip");
    }
    let tips = |offers: &[Suggestion]| -> Vec<bool> {
        offers.iter().map(|offer| offer.meal.tip).collect()
    };
    for step in 0..20 {
        let random = f64::from(step) / 20.0;
        let offers = home.offers(|_| (), random);
        assert_eq!(tips(&offers), [false; 3]);
        let offers = home.offers(|request| request.new_dishes = true, random);
        assert_eq!(tips(&offers), [false, false, true]);
    }
}

#[test]
fn none_of_three_says_less_of_each_than_a_refusal_of_one() {
    let home = Home::new();
    let ids = ["První", "Druhé", "Třetí"].map(|name| home.has(name, ["", "", ""]));
    // Sent twice, as from a phone that did not get the answer.
    for _ in 0..2 {
        none_of(&home.0, &ids, TODAY).expect("refused");
    }
    let one_evening: f64 = ids.iter().map(|id| home.refused(*id)).sum();
    assert!((one_evening - 0.5).abs() < 1e-9, "{one_evening}");

    // Later that evening somebody says it of one of them alone; that stays.
    refuse(&home.0, ids[0], During::Tonight, false, TODAY).expect("refused");
    again(&home.0, &ids, TODAY).expect("taken back");
    assert_eq!(ids.map(|id| home.refused(id)), [0.5, 0.0, 0.0]);

    // One that is not there any more is passed over, and nobody refuses the whole book.
    none_of(&home.0, &[999, ids[1]], TODAY).expect("refused");
    assert!(home.refused(ids[1]) > 0.0);
    assert!(none_of(&home.0, &[1, 2, 3, 4], TODAY).is_err());
}

#[test]
fn a_long_one_among_the_three_is_not_refused_for_the_weekend() {
    let home = Home::new();
    let long = home.has_with("Svíčková", ["", "", ""], |meal| meal.minutes = Some(180));
    none_of(&home.0, &[long], TODAY).expect("refused");
    let refused = Refusals::in_force(&home.0, TODAY).expect("refusals");
    let saturday = jiff::civil::date(2026, 12, 26);
    assert!(refused.of(long, TODAY) > 0.0);
    assert_eq!(refused.of(long, saturday), 0.0);
}
