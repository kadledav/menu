//! Finding a meal by its name and by what it is made of.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::department::Department;
use crate::error::AppError;
use crate::food::{Asked, basic_name, key_of};
use crate::ingredient::parse_lines;
use crate::store::{Meal, Store};
use crate::text::fold;

const MEAT: &str = "maso";
const FISH: &str = "ryba";

/// Words that stand for more kinds than their name says: people look for "ryba" and
/// mean a salmon too. Short on purpose, only what is common and clear.
const KINDS: &[(&str, &[&str])] = &[
    // Besides what is sold as meat and is no fish.
    (
        MEAT,
        &[
            "dog",
            "gothaj",
            "hotdog",
            "chorizo",
            "jaternice",
            "jitrnice",
            "klobása",
            "pancetta",
            "párek",
            "paštika",
            "prosciutto",
            "salám",
            "slanina",
            "škvarky",
            "šunka",
            "špek",
            "tlačenka",
            "vysočina",
        ],
    ),
    (
        FISH,
        &[
            "ančovičky",
            "candát",
            "kapr",
            "losos",
            "makrela",
            "matjes",
            "vlk",
            "pražma",
            "pstruh",
            "sardinka",
            "sleď",
            "štika",
            "treska",
            "tuňák",
            "zavináč",
        ],
    ),
    (
        "houby",
        &["hlíva", "hřib", "shiitake", "žampion", "portobello"],
    ),
];
/// Sold with meat and fish, and neither of them.
const SEAFOOD: &str = "chobotnice garnáty hřebenatky humr kalamáry kaviár \
                       krevety langusta mušle oliheň sépie slávky surimi";
/// The same for words that others start with: "krabička", "hlíva ústřičná".
const SEAFOOD_ONLY: &str = "krab ústřice";
/// What comes after a word that starts like this is no meat, whatever it is called:
/// "sójová klobása".
const MEATLESS: &[&str] = &[
    "bezmas",
    "bramborov",
    "brokolicov",
    "celerov",
    "cizrnov",
    "cockov",
    "cuketov",
    "fazolov",
    "houbov",
    "hrachov",
    "jackfruit",
    "kvetakov",
    "lilkov",
    "ovesn",
    "pohankov",
    "repov",
    "robi",
    "rostlinn",
    "smakoun",
    "sojov",
    "vegan",
    "vegetarian",
    "zampionov",
    "zeleninov",
];
/// The same for foods that are none themselves: "uzené tofu", "seitanové nudličky".
const NO_MEAT: &[&str] = &["seitan", "tempeh", "tofu"];
/// The same for kinds of dishes. They count only in the name of a meal: a broth among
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
    let (text, is_meatless) = without_meat(text);
    let asked = wanted(different_words(&text));
    let unwanted = if is_meatless {
        wanted(words_of(&[MEAT, FISH]))
    } else {
        Vec::new()
    };
    let meals = store.meals()?;
    let seafood = Seafood::new();
    let suits = |meal: &&Meal| {
        let says_so = || without_meat(&meal.data.name).1;
        !is_meatless || says_so() || has_none(meal, &unwanted, &seafood)
    };
    let mut found: Vec<Found> = meals
        .iter()
        .filter(suits)
        .filter_map(|meal| look(meal, &asked))
        .collect();
    found.sort_by_key(|found| !found.because.is_empty());
    Ok(found)
}

/// The text without "bez masa", and whether it was there.
fn without_meat(text: &str) -> (String, bool) {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let is_meat = |word: &str| Asked::words(word).first().is_some_and(is_word_for_meat);
    let at = words
        .windows(2)
        .position(|pair| fold(pair[0]) == "bez" && is_meat(pair[1]));
    if let Some(at) = at {
        words.drain(at..at + 2);
    }
    (words.join(" "), at.is_some())
}

/// "mas" may still become "máslo".
fn is_word_for_meat(word: &Asked) -> bool {
    word.means(MEAT) && !word.is_in("máslo")
}

/// Is it sure that the meal has none of them? Not of one without ingredients.
fn has_none(meal: &Meal, unwanted: &[Wanted], seafood: &Seafood) -> bool {
    let ingredients = parse_lines(&meal.data.ingredients);
    let is_there = |name: &str| seafood.is_in(name) || unwanted.iter().any(|word| word.is_in(name));
    !ingredients.is_empty()
        && !is_there(&meal.data.name)
        && !ingredients.iter().any(|item| is_there(&item.name))
}

fn words_of(kinds: &[&str]) -> Vec<Asked> {
    Asked::words(&kinds.join(" "))
}

fn any_fish() -> Vec<Asked> {
    let fish = KINDS.iter().filter(|(name, _)| *name == FISH);
    let kinds = fish.flat_map(|(_, kinds)| words_of(kinds));
    kinds.chain(words_of(&[FISH])).collect()
}

struct Seafood {
    kinds: Vec<Asked>,
    only: Vec<Asked>,
    fruits_of_the_sea: Vec<Asked>,
}

impl Seafood {
    fn new() -> Self {
        Self {
            kinds: words_of(&[SEAFOOD]),
            only: words_of(&[SEAFOOD_ONLY]),
            fruits_of_the_sea: words_of(&["mořské plody"]),
        }
    }

    fn is_in(&self, name: &str) -> bool {
        let is_only = |kind: &Asked| name.split_whitespace().any(|word| kind.means(word));
        self.kinds.iter().any(|kind| kind.is_in(name))
            || self.only.iter().any(is_only)
            || self.fruits_of_the_sea.iter().all(|word| word.is_in(name))
    }
}

/// A word somebody looks for, with those it stands for.
struct Wanted<'a> {
    word: Asked,
    kinds: Vec<Asked>,
    dishes: Vec<Asked>,
    /// Does it stand for all that is sold as meat?
    meat: Option<AnyMeat<'a>>,
}

struct AnyMeat<'a> {
    /// Where the household keeps what.
    placements: &'a HashMap<String, String>,
    /// They are sold with meat and are none.
    fish: Vec<Asked>,
    seafood: Seafood,
}

impl AnyMeat<'_> {
    /// Without "čočkové karbanátky", "rostlinná šunka" and "uzené tofu".
    fn without_meatless(name: &str) -> String {
        let mut words = name.split_whitespace();
        let mut left: Vec<&str> = Vec::new();
        while let Some(word) = words.next() {
            let plain = fold(word);
            let starts = |starts: &[&str]| starts.iter().any(|start| plain.starts_with(start));
            if starts(NO_MEAT) {
                left.pop_if(|before| !before.ends_with(','));
            }
            if !starts(MEATLESS) && !starts(NO_MEAT) {
                left.push(word);
            } else if !word.ends_with(',') {
                words.next();
            }
        }
        left.join(" ")
    }

    fn is_sold_as(&self, name: &str) -> bool {
        Department::is_meat(self.placements, &key_of(name), name)
            && !self.fish.iter().any(|fish| fish.is_in(name))
            && !self.seafood.is_in(name)
    }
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
            meat: is_meat.then(|| AnyMeat {
                placements,
                fish: any_fish(),
                seafood: Seafood::new(),
            }),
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
            Some(_) => AnyMeat::without_meatless(name).into(),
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
