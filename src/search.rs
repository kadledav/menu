//! Finding a meal by its name and by what it is made of.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::error::AppError;
use crate::food::{Asked, basic_name};
use crate::ingredient::parse_lines;
use crate::meatless::{
    FISH, HasMeat, KINDS_OF_FISH, KINDS_OF_MEAT, MEAT, Meat, is_word_for_meat, without_meatless,
    without_words_for_it,
};
use crate::store::{Meal, Store};

/// Words that stand for more kinds than their name says: people look for "ryba" and
/// mean a salmon too. Short on purpose, only what is common and clear.
const KINDS: &[(&str, &[&str])] = &[
    (MEAT, KINDS_OF_MEAT),
    (FISH, KINDS_OF_FISH),
    (
        "houby",
        &["hlíva", "hřib", "shiitake", "žampion", "portobello"],
    ),
];
/// The same as `KINDS` for dishes. They count only in the name of a meal: a broth among
/// the ingredients makes no soup.
const DISHES: &[(&str, &[&str])] = &[(
    "polévka",
    &[
        "boršč",
        "bramboračka",
        "česnečka",
        "gulášovka",
        "kulajda",
        "minestrone",
        "vývar",
        "zelňačka",
    ],
)];

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub id: i64,
    /// The ingredients it was found by, for what is not in its name.
    pub because: Vec<String>,
}

/// Nobody looks for more at once, and every word goes through all the recipes.
const MOST_WORDS: usize = 12;

/// The words to look for, each of them once.
fn different_words(text: &str) -> Vec<Asked> {
    let mut words = Asked::words(text);
    let mut known = HashSet::new();
    words.retain(|word| known.len() < MOST_WORDS && known.insert(word.as_typed().to_owned()));
    words
}

/// The family's own meals that have all the words, those with all of them in the
/// name first.
pub fn find(store: &Store, text: &str) -> Result<Vec<Found>, AppError> {
    let placements = store.placements()?;
    let wanted = |words: Vec<Asked>| -> Vec<Wanted> {
        let words = words.into_iter();
        words.map(|word| Wanted::new(word, &placements)).collect()
    };
    let (text, is_meatless) = without_words_for_it(text);
    let asked = wanted(different_words(&text));
    let meals = store.meals()?;
    let meat = Meat::new(&placements);
    let suits = |meal: &&Meal| !is_meatless || meat.is_in(meal) == HasMeat::No;
    let mut found: Vec<Found> = meals
        .iter()
        .filter(suits)
        .filter_map(|meal| look(meal, &asked))
        .collect();
    found.sort_by_key(|found| !found.because.is_empty());
    Ok(found)
}

fn words_of(kinds: &[&str]) -> Vec<Asked> {
    Asked::words(&kinds.join(" "))
}

/// A word somebody looks for, with those it stands for.
struct Wanted<'a> {
    word: Asked,
    kinds: Vec<Asked>,
    dishes: Vec<Asked>,
    /// Does it stand for all that is sold as meat?
    meat: Option<Meat<'a>>,
}

impl<'a> Wanted<'a> {
    fn new(word: Asked, placements: &'a HashMap<String, String>) -> Self {
        let is_meat = is_word_for_meat(&word);
        // "masa" is meat and not the start of "masala".
        let word = match Asked::words(MEAT).pop() {
            Some(meat) if is_meat => meat,
            _ => word,
        };
        let of = |table: &[(&str, &[&str])]| {
            let is_meant = |name| word.means(name) && (name != MEAT || is_meat);
            let meant = table.iter().filter(|(name, _)| is_meant(name));
            meant.flat_map(|(_, kinds)| words_of(kinds)).collect()
        };
        Self {
            kinds: of(KINDS),
            dishes: of(DISHES),
            meat: is_meat.then(|| Meat::new(placements)),
            word,
        }
    }

    fn is_in(&self, ingredient: &str) -> bool {
        let is_sold_as_meat = |name: &str| {
            let meat = self.meat.as_ref();
            meat.is_some_and(|meat| meat.is_sold_as(name))
        };
        let name = self.without_meatless(ingredient);
        let mut words = self.kinds.iter().chain([&self.word]);
        words.any(|word| word.is_in(&name)) || is_sold_as_meat(&name)
    }

    fn is_in_name(&self, meal: &str) -> bool {
        self.word.is_in(meal) || {
            let name = self.without_meatless(meal);
            let mut kinds = self.kinds.iter().chain(&self.dishes);
            kinds.any(|kind| kind.is_in(&name))
        }
    }

    fn without_meatless<'n>(&self, name: &'n str) -> Cow<'n, str> {
        match &self.meat {
            Some(_) => without_meatless(name).into(),
            None => name.into(),
        }
    }
}

fn look(meal: &Meal, asked: &[Wanted]) -> Option<Found> {
    let mut because: Vec<String> = Vec::new();
    let others = asked
        .iter()
        .filter(|word| !word.is_in_name(&meal.data.name));
    let mut ingredients = None;
    for word in others {
        let ingredients = ingredients.get_or_insert_with(|| parse_lines(&meal.data.ingredients));
        // One that is there for an earlier word needs no other name.
        if because.iter().any(|name| word.is_in(name)) {
            continue;
        }
        let found = ingredients.iter().find(|item| word.is_in(&item.name))?;
        because.push(basic_name(&found.name));
    }
    Some(Found {
        id: meal.id,
        because,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MealData;

    #[test]
    fn meals_are_found_by_words_in_any_form() {
        let meals = [
            ("Kuřecí plátky", "600 g kuřecí prsa\nsmetana ke šlehání"),
            ("Pečené kuře", "1 kuře\n1 kg brambory"),
            ("Bramborová kaše", "1 kg brambor\nmléko 250 ml"),
            ("Houbový kuba", "200 g kroupy\n20 g sušené houby"),
            ("Rýžový nákyp", "rýže 250 g\n1 l mléko\n3 vejce"),
            ("Těstoviny po uhlířsku", "400 g špagety\n4 žloutky\nslanina"),
            ("Máslový drobenkáč", "máslo 200 g"),
        ];
        let search = search_in(&meals);
        for (text, names) in [
            ("kure", &["Kuřecí plátky", "Pečené kuře"][..]),
            ("Kuřecí", &["Kuřecí plátky", "Pečené kuře"]),
            ("brambora", &["Bramborová kaše", "Pečené kuře: brambory"]),
            ("kuře brambory", &["Pečené kuře: brambory"]),
            ("brambory  kuře,", &["Pečené kuře: brambory"]),
            ("houba", &["Houbový kuba"]),
            ("sušené houby", &["Houbový kuba: sušené houby"]),
            ("rýže", &["Rýžový nákyp"]),
            ("vajíčka s mlékem", &["Rýžový nákyp: vejce, mléko"]),
            ("mas", &["Máslový drobenkáč"]),
            ("másla", &["Máslový drobenkáč"]),
            ("smet", &["Kuřecí plátky: smetana ke šlehání"]),
            ("nic takového", &[]),
        ] {
            assert_eq!(search(text), names, "{text}");
        }
        assert_eq!(search(" ").len(), 7);
        assert_eq!(search("?!").len(), 7);
    }

    #[test]
    fn a_word_for_a_kind_finds_what_belongs_to_it() {
        let search = search_in(&[
            ("Losos na másle", "600 g losos\nmáslo"),
            ("Těstoviny s tuňákem", "400 g těstoviny\n2 plechovky tuňák"),
            ("Obalované prsty", "500 g filé z tresky\nstrouhanka"),
            ("Pstruh na kmíně", "4 pstruzi\nkmín"),
            ("Kuřecí kari", "500 g kuřecí prsa\nrýže\nrybízový džem"),
            ("Rybí polévka", "500 g rybí filé"),
            ("Krémová omáčka", "250 g žampiony\nsmetana"),
            ("Smaženice", "300 g houby\nvejce"),
            ("Kulajda", "200 g hřiby\nbrambory"),
            ("Hovězí vývar", "1 kg hovězí"),
            ("Rizoto", "300 g rýže\n1 l zeleninový vývar"),
        ]);
        for (text, names) in [
            (
                "ryba",
                &[
                    "Losos na másle",
                    "Pstruh na kmíně",
                    "Rybí polévka",
                    "Těstoviny s tuňákem",
                    "Obalované prsty: filé z tresky",
                ][..],
            ),
            ("ryby máslo", &["Losos na másle"]),
            (
                "houby",
                &[
                    "Krémová omáčka: žampiony",
                    "Kulajda: hřiby",
                    "Smaženice: houby",
                ],
            ),
            ("polévka", &["Hovězí vývar", "Kulajda", "Rybí polévka"]),
            ("polévky s houbami", &["Kulajda: hřiby"]),
            // Still being typed: nobody knows yet that it is going to be a fish.
            ("ry", &["Rybí polévka", "Kuřecí kari: rýže", "Rizoto: rýže"]),
            ("losos", &["Losos na másle"]),
            ("vývar", &["Hovězí vývar", "Rizoto: zeleninový vývar"]),
        ] {
            assert_eq!(search(text), names, "{text}");
        }
    }

    #[test]
    fn a_long_text_is_a_few_words() {
        let words = |text: &str| -> Vec<String> {
            let words = different_words(text);
            words
                .iter()
                .map(|word| word.as_typed().to_owned())
                .collect()
        };
        assert_eq!(words("Kuře s rýží, kuře"), ["kure", "ryzi"]);
        assert_eq!(words(&"maso ".repeat(2000)), ["maso"]);
        let many: Vec<String> = (0..2000).map(|number| format!("maso{number}")).collect();
        assert_eq!(words(&many.join(" ")), many[..MOST_WORDS]);
    }

    #[test]
    fn meat_is_no_fish_and_without_meat_there_is_neither() {
        let search = search_in(&[
            ("Svíčková", "1 kg hovězí zadní\nsmetana"),
            ("Kuře na paprice", "1 kuře\nsmetana"),
            ("Vepřové maso v mrkvi", "600 g vepřová plec\nmrkev"),
            ("Tikka masala", "500 g kuřecí prsa\n1 lžíce garam masala"),
            ("Cizrna masala", "400 g cizrna\n1 lžíce garam masala"),
            ("Koleno s křenem", "1 kg uzené maso\nkřen"),
            ("Fleky", "300 g těstoviny\n200 g šunka"),
            ("Losos s brokolicí", "600 g losos\nbrokolice"),
            ("Prsty s kaší", "2 balení rybí prsty\nbrambory"),
            ("Paella", "300 g rýže\n200 g krevety"),
            ("Koprovka", "mořská sůl\nsmetana\n8 vajec\nkopr\nmáslo"),
            ("Guláš od babičky", ""),
        ]);
        let meat = [
            "Vepřové maso v mrkvi",
            "Fleky: šunka",
            "Koleno s křenem: uzené maso",
            "Kuře na paprice: kuře",
            "Svíčková: hovězí zadní",
            "Tikka masala: kuřecí prsa",
        ];
        for (text, names) in [
            ("maso", &meat[..]),
            ("masa", &meat),
            (
                "maso smetana",
                &[
                    "Kuře na paprice: kuře, smetana",
                    "Svíčková: hovězí zadní, smetana",
                ],
            ),
            ("masala", &["Cizrna masala", "Tikka masala"]),
            ("ryba", &["Losos s brokolicí", "Prsty s kaší: rybí prsty"]),
            ("bez masa", &["Cizrna masala", "Koprovka"]),
            ("Bez masa se smetanou", &["Koprovka: smetana"]),
            ("koprovka bez masa", &["Koprovka"]),
        ] {
            assert_eq!(search(text), names, "{text}");
        }
    }

    #[test]
    fn sausages_and_seafood_are_not_without_meat_and_lentils_are() {
        for name in [
            "jaternice",
            "jitrnice",
            "tlačenka",
            "gothaj",
            "vysočina",
            "hot dog",
            "hotdogy",
            "škvarky",
            "ančovičky",
            "mušle",
            "rostlinná smetana a šunka",
            "krabí tyčinky",
            "kraby",
            "mražené mořské plody",
            "humří máslo",
            "ústřicová omáčka",
            "kaviár",
            "tofu a klobása",
        ] {
            let search = search_in(&[("Večeře", &format!("200 g {name}\nchleba"))]);
            assert!(search("bez masa").is_empty(), "{name}");
        }
        let salad = search_in(&[("Čočkový salát s klobásou", "200 g čočka\n1 klobása")]);
        assert!(salad("bez masa").is_empty());
        assert_eq!(salad("maso"), ["Čočkový salát s klobásou"]);
        for name in [
            "rostlinná šunka",
            "čočkové karbanátky",
            "veganské párky",
            "zeleninový vývar",
            "sójové maso",
            "sojové nudličky",
            "sójová klobása",
            "květákové řízky",
            "celerové řízky",
            "bramborový guláš",
            "uzené tofu",
            "seitanové plátky",
            "robi maso",
            "krabička hlívy ústřičné",
            "lesní plody",
            "mořská sůl",
        ] {
            let search = search_in(&[("Večeře", &format!("200 g {name}\nchleba"))]);
            assert_eq!(search("bez masa"), ["Večeře"], "{name}");
            assert!(search("maso").is_empty(), "{name}");
        }
        let search = search_in(&[("Čočkové karbanátky", "200 g čočka\n1 vejce")]);
        assert_eq!(search("bez masa"), ["Čočkové karbanátky"]);
    }

    #[test]
    fn a_meal_is_found_by_its_own_name() {
        let names = [
            "Sójové maso na smetaně",
            "Čočka bez masa",
            "Robi maso s rýží",
            "Vegetariánská klobása",
        ];
        let search = search_in(&names.map(|name| (name, "smetana")));
        for name in names {
            assert!(search(name).contains(&name.to_owned()), "{name}");
        }
        assert_eq!(search("sójové maso"), ["Sójové maso na smetaně"]);
        assert!(search("maso").contains(&"Sójové maso na smetaně".to_owned()));
    }

    /// Looks among those meals; what a meal was found by follows its name.
    fn search_in(meals: &[(&str, &str)]) -> impl Fn(&str) -> Vec<String> + use<> {
        let store = Store::in_memory().expect("in-memory database");
        for (name, ingredients) in meals {
            let meal = MealData {
                name: (*name).to_owned(),
                servings: 4,
                minutes: None,
                kids_eat: true,
                ingredients: (*ingredients).to_owned(),
                steps: String::new(),
            };
            store.add_meal(&meal).expect("added");
        }
        move |text| {
            let found = find(&store, text).expect("found").into_iter();
            found
                .map(|found| {
                    let name = store.meal(found.id).expect("a meal").data.name;
                    match found.because.is_empty() {
                        true => name,
                        false => format!("{name}: {}", found.because.join(", ")),
                    }
                })
                .collect()
        }
    }
}
