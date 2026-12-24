//! Which part of a shop a thing is in, in the order a usual Czech supermarket
//! is walked through.
//!
//! Closed lists on purpose, as in `food`. What they do not know is among the
//! others, and the household can put it elsewhere.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::food::Food;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Department {
    Produce,
    Bakery,
    Meat,
    Deli,
    Dairy,
    Pantry,
    Spices,
    Frozen,
    Drinks,
    Household,
    Other,
}

use Department::{
    Bakery, Dairy, Deli, Drinks, Frozen, Household, Meat, Other, Pantry, Produce, Spices,
};

/// As the page shows it.
#[derive(Debug, Serialize)]
pub struct Titled {
    pub code: Department,
    pub title: &'static str,
}

/// All of them in the order of the shop. Frozen food waits for the end, so
/// that it does not thaw.
pub const DEPARTMENTS: &[Titled] = &[
    titled(Produce, "Zelenina a ovoce"),
    titled(Bakery, "Pečivo"),
    titled(Meat, "Maso a ryby"),
    titled(Deli, "Uzeniny a lahůdky"),
    titled(Dairy, "Mléčné a vejce"),
    titled(Pantry, "Trvanlivé"),
    titled(Spices, "Koření"),
    titled(Drinks, "Nápoje"),
    titled(Household, "Drogerie"),
    titled(Frozen, "Mražené"),
    titled(Other, "Ostatní"),
];

const fn titled(code: Department, title: &'static str) -> Titled {
    Titled { code, title }
}

/// Names of things and where they are. The one with the most words in common
/// decides; of equal ones the first. So the words that decide whatever stands
/// next to them come first: chicken broth is a broth, a frozen pea is frozen.
const THINGS: &[(Department, &[&str])] = &[
    (Frozen, &["mražený", "zmrzlina", "nanuk"]),
    (
        Household,
        &[
            "alobal",
            "aviváž",
            "baterie",
            "čisticí",
            "deodorant",
            "dezinfekce",
            "drátěnka",
            "holení",
            "houba na nádobí",
            "houbička",
            "hygienický",
            "jar",
            "kapesník",
            "krém",
            "leštidlo",
            "mýdlo",
            "myčka",
            "nádobí",
            "osvěžovač",
            "papír",
            "papírový",
            "pečicí papír",
            "plenka",
            "potravinová fólie",
            "prací",
            "prášek",
            "pytel",
            "pytle",
            "ručník",
            "sáček",
            "savo",
            "svíčka",
            "šampon",
            "tampon",
            "tělový",
            "toaletní",
            "ubrousek",
            "utěrka",
            "vata",
            "vatový",
            "vložka",
            "WC",
            "zubní",
            "zubní pasta",
            "žiletka",
            "opalovací krém",
            "opalovací mléko",
            "čisticí mléko",
            "tělové mléko",
            "čisticí písek",
            "dětský olej",
            "sůl do myčky",
            "krém na ruce",
        ],
    ),
    (
        Spices,
        &[
            "koření",
            "bobkový list",
            "černý kmín",
            "chilli vločky",
            "granulovaný česnek",
            "granulovaná cibule",
            "kari listy",
            "mletá paprika",
            "mletý koriandr",
            "mletý zázvor",
            "muškátový oříšek",
            "pálivá paprika",
            "sladká paprika",
            "sušená bazalka",
            "sušená cibule",
            "sušená petržel",
            "sušený česnek",
            "sušený kopr",
            "sušený koriandr",
            "uzená paprika",
            "vanilkový lusk",
        ],
    ),
    (
        Frozen,
        &[
            "edamame",
            "hranolky",
            "krokety",
            "rybí prsty",
            "těsto na gyoza",
            "plněné taštičky",
        ],
    ),
    (
        Pantry,
        &[
            "bonbon",
            "bujon",
            "čaj",
            "čipsy",
            "chipsy",
            "čokoláda",
            "džem",
            "kakao",
            "káva",
            "kompot",
            "konzerva",
            "křupky",
            "lupínky",
            "majonéza",
            "marmeláda",
            "müsli",
            "nakládaný",
            "nudle",
            "omáčka",
            "papriková pasta",
            "pasta",
            "pesto",
            "piškot",
            "polévka",
            "protlak",
            "puding",
            "pyré",
            "semínko",
            "sterilovaný",
            "strouhaný kokos",
            "strouhaný perník",
            "sušenka",
            "sušený",
            "škrob",
            "těstoviny",
            "vločky",
            "vývar",
            "zavařenina",
            "želatina",
            "arašídové máslo",
            "balsamikový krém",
            "citronová šťáva",
            "drcená rajčata",
            "kokosové mléko",
            "kondenzované mléko",
            "kukuřičný chléb",
            "kypřicí prášek",
            "kyselé okurky",
            "loupaná rajčata",
            "nakládané houby",
            "prášek do pečiva",
            "pudinkový prášek",
            "rajčata krájená",
            "rajčata pelati",
            "rýžový papír",
            "slané tyčinky",
            "smažená cibulka",
            "sušená rajčata",
            "sušené droždí",
            "sušené houby",
            "taco skořápky",
        ],
    ),
    (
        Deli,
        &[
            "klobása",
            "chorizo",
            "paštika",
            "párek",
            "pomazánka",
            "prosciutto",
            "salám",
            "slanina",
            "šunka",
            "špek",
            "tlačenka",
            "uzený",
            "bramborový salát",
            "pancetta",
            "vlašský salát",
            "hummus",
        ],
    ),
    (
        Meat,
        &["uzená makrela", "uzený losos", "uzený pstruh", "surimi"],
    ),
    (
        Dairy,
        &[
            "sýr",
            "čerstvý sýr",
            "uzený sýr",
            "jogurt",
            "kefír",
            "tvaroh",
            "smetana",
            "tofu",
            "listové těsto",
            "linecké těsto",
            "pizza těsto",
            "smetanový jogurt",
        ],
    ),
    (
        Drinks,
        &[
            "cola",
            "džus",
            "kofola",
            "limonáda",
            "malinovka",
            "minerálka",
            "minerální",
            "mošt",
            "nápoj",
            "pivo",
            "prosecco",
            "rum",
            "sekt",
            "sirup",
            "šťáva",
            "tonik",
            "víno",
            "vodka",
            "voda",
            "whisky",
        ],
    ),
    (
        Bakery,
        &[
            "bageta",
            "buchta",
            "bulka",
            "focaccia",
            "houska",
            "chléb",
            "chlebíček",
            "knedlík",
            "koláč",
            "kobliha",
            "loupák",
            "muffin",
            "pečivo",
            "pita",
            "raženka",
            "rohlík",
            "strouhanka",
            "strouhaná houska",
            "toust",
            "toustový chléb",
            "tortilla",
            "vánočka",
            "veka",
            "závin",
            "croissant",
            "žemle",
        ],
    ),
    (
        Meat,
        &[
            "biftek",
            "bůček",
            "candát",
            "filé",
            "filet",
            "hovězí",
            "chobotnice",
            "jehněčí",
            "játra",
            "kachna",
            "kalamáry",
            "kapr",
            "karbanátek",
            "kližka",
            "kotleta",
            "králík",
            "krkovice",
            "krůta",
            "krocan",
            "křídla",
            "kuře",
            "kuřecí",
            "kýta",
            "losos",
            "makrela",
            "maso",
            "matjes",
            "mletý",
            "panenka",
            "plec",
            "pražma",
            "prsa",
            "pstruh",
            "roštěná",
            "ryba",
            "řízek",
            "sleď",
            "slávka",
            "steak",
            "stehno",
            "svíčková",
            "telecí",
            "treska",
            "vepřový",
            "vlk",
            "zavináč",
            "žebra",
            "tuňákový steak",
        ],
    ),
    (
        Produce,
        &[
            "ananas",
            "angrešt",
            "artyčok",
            "avokádo",
            "banán",
            "batát",
            "bazalka",
            "borůvka",
            "brambora",
            "brokolice",
            "broskev",
            "bylinky",
            "celer",
            "cibule",
            "cibulka",
            "citron",
            "cuketa",
            "čekanka",
            "česnek",
            "dýně",
            "endivie",
            "estragon",
            "fenykl",
            "granátové jablko",
            "grep",
            "houby",
            "hroznové víno",
            "hrozny",
            "hruška",
            "hříbky",
            "chilli papričky",
            "chřest",
            "jablko",
            "jahoda",
            "jarní cibulka",
            "kapusta",
            "kaki",
            "kapie",
            "kedlubna",
            "kiwi",
            "klas",
            "klíčky",
            "kopr",
            "koriandr",
            "křen",
            "květák",
            "lilek",
            "limetka",
            "lišky",
            "lístky máty",
            "maliny",
            "mandarinka",
            "mango",
            "mangold",
            "máta",
            "meloun",
            "meruňka",
            "mrkev",
            "nektarinka",
            "okurka",
            "ostružiny",
            "ovoce",
            "pak choi",
            "paprika",
            "paprička",
            "pastinák",
            "patizon",
            "pažitka",
            "petržel",
            "polníček",
            "pomeranč",
            "pomelo",
            "pórek",
            "rajče",
            "rukola",
            "rybíz",
            "řepa",
            "řeřicha",
            "ředkev",
            "ředkvička",
            "řapíkatý celer",
            "salát",
            "salátový",
            "šalotka",
            "švestka",
            "třešně",
            "tuřín",
            "višně",
            "zelenina",
            "zelí",
            "zázvor",
            "žampion",
            "baby špenát",
        ],
    ),
    (Frozen, &["fazolové lusky", "hrášek", "krevety", "špenát"]),
    (
        Dairy,
        &[
            "acidofilní",
            "brie",
            "burrata",
            "čedar",
            "droždí",
            "eidam",
            "feta",
            "gouda",
            "gruyère",
            "halloumi",
            "hermelín",
            "lučina",
            "margarín",
            "mascarpone",
            "máslo",
            "mléko",
            "mozzarella",
            "niva",
            "parmazán",
            "podmáslí",
            "ricotta",
            "sádlo",
            "šlehačka",
            "vejce",
            "žervé",
        ],
    ),
    (
        Spices,
        &[
            "anýz",
            "badyán",
            "garam masala",
            "hřebíček",
            "chilli",
            "kardamom",
            "kari",
            "kmín",
            "kurkuma",
            "majoránka",
            "oregano",
            "pepř",
            "rozmarýn",
            "saturejka",
            "skořice",
            "sůl",
            "sumak",
            "šafrán",
            "šalvěj",
            "tymián",
            "vanilka",
            "vegeta",
            "římský kmín",
        ],
    ),
    (
        Pantry,
        &[
            "ančovičky",
            "arašídy",
            "bulgur",
            "cizrna",
            "cukr",
            "čatní",
            "čočka",
            "dashi",
            "fazole",
            "fleky",
            "gnocchi",
            "gochujang",
            "halušky",
            "hořčice",
            "hrách",
            "jáhly",
            "kapary",
            "kaštany",
            "kečup",
            "kešu",
            "kokos",
            "kroupy",
            "krupice",
            "kukuřice",
            "kuskus",
            "kyselé zelí",
            "kysané zelí",
            "lasagne",
            "linguine",
            "mák",
            "mandle",
            "med",
            "mirin",
            "miso",
            "mouka",
            "nori",
            "nutella",
            "ocet",
            "olej",
            "olivy",
            "ořech",
            "oříšek",
            "pappardelle",
            "penne",
            "perník",
            "pohanka",
            "polenta",
            "povidla",
            "quinoa",
            "rigatoni",
            "rozinky",
            "rýže",
            "sezam",
            "soda",
            "sója",
            "sójový",
            "sardinka",
            "špagety",
            "špecle",
            "tahini",
            "tortellini",
            "tuňák",
            "tyčinky",
            "vrtule",
            "wasabi",
            "žvýkačka",
        ],
    ),
];

struct Rule {
    food: Food,
    department: Department,
}

/// Every name in stems. They are needed for every line of every list, so they
/// are worked out once.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rules = THINGS.iter().flat_map(|(department, names)| {
        names.iter().filter_map(|name| {
            Some(Rule {
                food: Food::named(name)?,
                department: *department,
            })
        })
    });
    rules.collect()
});

impl Department {
    /// Its name in the database, the same as in the JSON.
    pub const fn code(self) -> &'static str {
        match self {
            Produce => "produce",
            Bakery => "bakery",
            Meat => "meat",
            Deli => "deli",
            Dairy => "dairy",
            Pantry => "pantry",
            Spices => "spices",
            Drinks => "drinks",
            Household => "household",
            Frozen => "frozen",
            Other => "other",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let titled = DEPARTMENTS.iter().find(|titled| titled.code.code() == code);
        titled.map(|titled| titled.code)
    }

    /// Where a food, or anything else that is bought, most likely is.
    pub fn of(food: &Food) -> Self {
        let mut best: Option<(usize, Self)> = None;
        for rule in RULES.iter() {
            let Some(words) = rule.food.words_within(food) else {
                continue;
            };
            if best.is_none_or(|(most, _)| words > most) {
                best = Some((words, rule.department));
            }
        }
        best.map_or(Other, |(_, department)| department)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_where_people_look_for_them() {
        for (department, names) in [
            (
                Produce,
                &[
                    "brambory",
                    "mrkve",
                    "červená paprika",
                    "rajčat",
                    "červená cibule",
                    "salátová okurka",
                    "banány",
                    "kořenová petržel",
                    "čerstvá bazalka",
                    "ledový salát",
                    "hroznové víno",
                    "zázvor",
                ][..],
            ),
            (
                Bakery,
                &["rohlíky", "chleba", "toustový chléb", "houskový knedlík"],
            ),
            (
                Meat,
                &[
                    "kuřecí prsa",
                    "mleté maso",
                    "hovězí na guláš",
                    "treska filé",
                    "vepřová krkovice",
                    "uzený losos",
                ],
            ),
            (
                Deli,
                &[
                    "šunka",
                    "kuřecí šunka",
                    "uzené maso",
                    "párky",
                    "vlašský salát",
                ],
            ),
            (
                Dairy,
                &[
                    "mléko",
                    "mléka",
                    "vajec",
                    "máslo",
                    "čerstvý sýr",
                    "zakysaná smetana",
                    "bílý jogurt",
                ],
            ),
            (
                Pantry,
                &[
                    "rýže",
                    "hladká mouka",
                    "kuřecí vývar",
                    "rajčata krájená",
                    "rajčatový protlak",
                    "kokosové mléko",
                    "sójová omáčka",
                    "vaječné nudle",
                    "arašídové máslo",
                    "sterilované okurky",
                    "prášek do pečiva",
                    "olivový olej",
                    "rýžový papír",
                    "kari pasta",
                ],
            ),
            (
                Spices,
                &[
                    "sůl",
                    "mletý pepř",
                    "mletá paprika",
                    "nové koření",
                    "bobkový list",
                    "římský kmín",
                ],
            ),
            (
                Frozen,
                &[
                    "mražený hrášek",
                    "zmrzlina",
                    "mražená zelenina",
                    "hranolky",
                    "mražené maliny",
                ],
            ),
            (
                Drinks,
                &["pivo", "bílé víno", "perlivá voda", "pomerančový džus"],
            ),
            (
                Household,
                &[
                    "toaletní papír",
                    "papírové utěrky",
                    "zubní pasta",
                    "sůl do myčky",
                    "tablety do myčky",
                    "prací prášek",
                    "houbička na nádobí",
                    "pytle do koše",
                    "opalovací mléko",
                ],
            ),
            (Other, &["žárovka", "dárek pro babičku", "granule"]),
        ] {
            for name in names {
                let food = Food::named(name).expect("a name");
                assert_eq!(Department::of(&food), department, "{name}");
            }
        }
    }

    #[test]
    fn every_department_has_a_title_and_every_name_a_place() {
        let mut names: Vec<String> = Vec::new();
        for (department, things) in THINGS {
            assert!(DEPARTMENTS.iter().any(|titled| titled.code == *department));
            for thing in *things {
                let food = Food::named(thing).expect("a name");
                assert!(!names.contains(&food.key()), "{thing} is there twice");
                names.push(food.key());
                assert_eq!(Department::of(&food), *department, "{thing}");
            }
        }
        assert_eq!(DEPARTMENTS.len(), 11);
        for titled in DEPARTMENTS {
            let code = titled.code.code();
            assert_eq!(serde_json::json!(titled.code), code);
            assert_eq!(Department::from_code(code), Some(titled.code));
        }
    }
}
