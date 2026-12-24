use super::*;
use crate::store::MealData;

fn is_suggested(name: &str, minutes: u32) -> bool {
    let store = Store::in_memory().expect("in-memory database");
    let data = MealData {
        name: name.to_owned(),
        servings: 4,
        minutes: Some(minutes),
        kids_eat: true,
        ingredients: String::new(),
        steps: String::new(),
    };
    let id = store.add_meal(&data).expect("added");
    is_worth_it(&store.meal(id).expect("a meal"))
}

#[test]
fn only_what_is_as_good_the_next_day_is_suggested() {
    for (name, minutes) in [
        ("Hovězí guláš", 120),
        ("Čočková polévka", 35),
        ("Zapečené těstoviny", 75),
        ("Kuře na kari", 40),
    ] {
        assert!(is_suggested(name, minutes), "{name}");
    }
    for (name, minutes) in [
        ("Omeleta", 15),
        ("Špagety s rajčaty", 25),
        ("Bramborový salát", 90),
        ("Smažený sýr", 60),
        ("Vepřové řízky", 60),
        ("Domácí sushi", 90),
    ] {
        assert!(!is_suggested(name, minutes), "{name}");
    }
}
