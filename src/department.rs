//! Which part of a shop a thing is in, in the order a usual Czech supermarket
//! is walked through.
//!
//! Closed lists on purpose, as in `food`. What they do not know is among the
//! others, and the household can put it elsewhere.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::food::{Food, head, key_of};
use crate::text::fold;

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
    titled(Other, "Ostatní"),
    titled(Frozen, "Mražené"),
];

const fn titled(code: Department, title: &'static str) -> Titled {
    Titled { code, title }
}

/// Names of things and where they are. The one with the most words in common
/// decides; of equal ones the first. So the words that decide whatever stands
/// next to them come first: chicken broth is a broth, a frozen pea is frozen.
/// Words people say and brands they mean are here too.
const THINGS: &[(Department, &[&str])] = &[
    (
        Other,
        &[
            "granule",
            "hračka",
            "kočičí",
            "kočkolit",
            "krmení",
            "krmivo",
            "pamlsek",
            "psí",
            "stelivo",
            "žrádlo",
            "pro psa",
            "pro pejska",
            "pro kočku",
            "pro kočičku",
            "pro kotě",
            "pro štěně",
            "pro ptáky",
            "pro ptáčky",
            "pro králíka",
            "pro morče",
            "pro křečka",
        ],
    ),
    (
        Frozen,
        &[
            "mražený",
            "zmrzlina",
            "nanuk",
            "zmražený",
            "ledňáček",
            "zmrzka",
            "nanuci",
            "led",
            "ledová tříšť",
            "kostky ledu",
        ],
    ),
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
            "špejle",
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
            "antiperspirant",
            "balzám",
            "bepanthen",
            "brčko",
            "cif",
            "domestos",
            "fólie",
            "filtr",
            "gel",
            "gumička do vlasů",
            "hadr",
            "hadřík",
            "hajzlpapír",
            "holicí",
            "holítko",
            "intimky",
            "jednorázový",
            "kelímek",
            "čištění",
            "odvápňovač",
            "prachovka",
            "prací prostředek",
            "příbory",
            "prskavka",
            "sprej",
            "toner",
            "řasenka",
            "make up",
            "tampónek",
            "vůně",
            "žínka",
            "balicí papír",
            "jelení lůj",
            "pomáda",
            "dětská pasta",
            "alpa",
            "francovka",
            "ibalgin",
            "kapky",
            "kašel",
            "lékárnička",
            "obvaz",
            "paralen",
            "teploměr",
            "vitamín",
            "vodní kámen",
            "kapesníček",
            "kartáček",
            "kondicionér",
            "kondom",
            "košťátko",
            "krtek",
            "mejdlo",
            "mikroten",
            "mop",
            "náplast",
            "nehty",
            "odlakovač",
            "odličovací",
            "odpadky",
            "odstraňovač",
            "okena",
            "okna",
            "opalovák",
            "pampers",
            "pampersky",
            "pamprsky",
            "párátko",
            "plenkový",
            "pleny",
            "plíny",
            "plínky",
            "podlaha",
            "praní",
            "prezervativ",
            "prostředek",
            "pytlík",
            "repelent",
            "rukavice",
            "saponát",
            "sirky",
            "slipovky",
            "smetáček",
            "smeták",
            "sprcháč",
            "sprchový",
            "sudocrem",
            "toaleťák",
            "vanish",
            "vlasy",
            "zápalky",
            "zapalovač",
            "zoubky",
            "zuby",
            "do koupele",
            "do uší",
            "micelární voda",
            "pleťová voda",
            "pleťové mléko",
            "mycí houba",
            "ústní voda",
            "tyčinky do uší",
            "papírový talíř",
            "baterka",
            "vlhčený",
        ],
    ),
    (
        Spices,
        &[
            "česnekový prášek",
            "chilli prášek",
            "cibulový prášek",
            "dochucovadlo",
            "fenyklové semínko",
            "hořčičné semínko",
            "jalovec",
            "kari prášek",
            "koření",
            "koření pěti vůní",
            "koriandrové semínko",
            "kuličky jalovce",
            "kuličky pepře",
            "maggi",
            "masala",
            "muškátový květ",
            "pískavice",
            "ras el hanout",
            "semínka koriandru",
            "sušená petrželka",
            "sušené bylinky",
            "sušené chilli",
            "sušené papričky",
            "sušený estragon",
            "sušený libeček",
            "sušený zázvor",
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
            "provensálské bylinky",
            "italské bylinky",
            "podravka",
            "vanilkový extrakt",
            "sušené oregano",
            "sušený tymián",
            "sušený rozmarýn",
            "sušená majoránka",
            "sušená máta",
            "sušená pažitka",
            "sušená šalvěj",
            "mletá šalvěj",
        ],
    ),
    (
        Frozen,
        &[
            "edamame",
            "hranolky",
            "krokety",
            "meruňkový knedlík",
            "rybí prsty",
            "špenátový protlak",
            "švestkový knedlík",
            "těsto na gyoza",
            "plněné taštičky",
            "americké brambory",
            "dukátky",
            "nugety",
            "nugetky",
            "ovocný knedlík",
            "mražené listové těsto",
        ],
    ),
    (
        Pantry,
        &[
            "balzamikový krém",
            "bambusové výhonky",
            "bonbon",
            "bujon",
            "čaj",
            "čipsy",
            "chipsy",
            "čokoláda",
            "datlový sirup",
            "džem",
            "kakao",
            "káva",
            "kokosová smetana",
            "kokosový krém",
            "kompot",
            "kompotovaný",
            "konzerva",
            "konzervovaný",
            "křupky",
            "kvašený",
            "limetková šťáva",
            "lupínky",
            "majonéza",
            "marmeláda",
            "müsli",
            "nakládaný",
            "nudle",
            "olej ve spreji",
            "omáčka",
            "papriková pasta",
            "pasírovaný",
            "pasta",
            "pesto",
            "piškot",
            "plechovka ananasu",
            "plechovka rajčat",
            "polévka",
            "protlak",
            "puding",
            "pyré",
            "rýžové víno",
            "sekaná rajčata",
            "sekané ořechy",
            "semínko",
            "sterilovaný",
            "strouhaný kokos",
            "strouhaný perník",
            "sušenka",
            "sušený",
            "ve vlastní šťávě",
            "zálivka",
            "škrob",
            "těstoviny",
            "vločky",
            "vývar",
            "zavařenina",
            "želatina",
            "arašídové máslo",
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
            "ajvar",
            "burákové máslo",
            "lískooříškový krém",
            "bebe",
            "beraní rohy",
            "bramborák",
            "burizony",
            "čalamáda",
            "cukrářský",
            "esíčka",
            "feferonky",
            "kandovaný",
            "kozí rohy",
            "kuličky",
            "luštěniny",
            "marcipán",
            "mentos",
            "mungo",
            "nesquik",
            "ozdoby na dort",
            "pistácie",
            "poleva",
            "potravinářské barvivo",
            "seitan",
            "směs na chleba",
            "směs na palačinky",
            "sójové maso",
            "sriracha",
            "sypání na dort",
            "tic tac",
            "v plechovce",
            "v pytlíku",
            "varný sáček",
            "ze sáčku",
            "worcester",
            "zavařený",
            "zdobení",
            "dětské mléko",
            "bonboniera",
            "bramborová kaše",
            "brambůrky",
            "cereálie",
            "cereálky",
            "cornflakes",
            "čokoládka",
            "čokoška",
            "dezertní",
            "dresink",
            "dresing",
            "gumoví medvídci",
            "granola",
            "granko",
            "hami",
            "haribo",
            "instantní",
            "kafe",
            "kapsička",
            "kaše",
            "kávový",
            "kinder",
            "knäckebrot",
            "krekr",
            "krém na dort",
            "čokoládový krém",
            "oříškový krém",
            "lentilky",
            "lízátko",
            "masox",
            "nachos",
            "nescafé",
            "nutrilon",
            "oplatka",
            "passata",
            "piknik",
            "popcorn",
            "přesnídávka",
            "příkrm",
            "pudink",
            "racio",
            "salko",
            "sójovka",
            "sterilky",
            "sunar",
            "tatarka",
            "tatranka",
            "výživa",
            "agávový sirup",
            "javorový sirup",
            "dětská krupička",
            "kojenecké mléko",
            "umělé mléko",
            "rýžový chlebíček",
            "kukuřičný chlebíček",
            "v prášku",
            "v sáčku",
            "ve sklenici",
            "v konzervě",
            "ve skle",
            "kapsle do kávovaru",
            "mandlové máslo",
        ],
    ),
    (
        Deli,
        &[
            "bacon",
            "bresaola",
            "pečené kuře",
            "grilované kuře",
            "čabajka",
            "jamón",
            "kabanos",
            "klobása",
            "chorizo",
            "mortadella",
            "nakládaný hermelín",
            "paštika",
            "roastbeef",
            "škvarky",
            "párek",
            "pomazánka",
            "prosciutto",
            "salám",
            "salsiccia",
            "serrano",
            "slanina",
            "šunka",
            "sušená šunka",
            "špek",
            "tlačenka",
            "uzený",
            "bramborový salát",
            "pancetta",
            "vlašský salát",
            "hummus",
            "aspik",
            "utopenci",
            "rybí salát",
            "vajíčkový salát",
            "anglická",
            "buřt",
            "debrecínka",
            "gothaj",
            "herkules",
            "jelito",
            "jitrnice",
            "játrovka",
            "junior",
            "klobáska",
            "lunchmeat",
            "poličan",
            "sekaná",
            "špekáček",
            "vlašák",
            "vysočina",
            "pařížský salát",
            "salát s majonézou",
        ],
    ),
    (
        Meat,
        &["uzená makrela", "uzený losos", "uzený pstruh", "surimi"],
    ),
    (
        Dairy,
        &[
            "brynza",
            "sádlo",
            "sýr",
            "čerstvý sýr",
            "uzené tofu",
            "uzený sýr",
            "jogurt",
            "kefír",
            "tvaroh",
            "vejce",
            "smetana",
            "tofu",
            "listové těsto",
            "linecké těsto",
            "pizza těsto",
            "smetanový jogurt",
            "čokoládový puding",
            "čokoládový pudink",
            "proteinový puding",
            "proteinový pudink",
            "apetito",
            "šlehačka ve spreji",
            "camembert",
            "cheddar",
            "ementál",
            "kravička",
            "pomazánkové",
            "veselá kráva",
            "sýrové nitě",
            "těsto",
            "gervais",
            "jogurtík",
            "korbáček",
            "kvasnice",
            "kynuté těsto",
            "ledová káva",
            "lipánek",
            "monte",
            "mléčná rýže",
            "mléčný dezert",
            "mléčný řez",
            "kinder mléčný řez",
            "parenica",
            "pribináček",
            "taveňák",
            "termix",
            "tvarohový krém",
            "tvarohový dezert",
            "tvarůžky",
            "jogurtový nápoj",
            "jogurtový dezert",
            "zakysanka",
            "zakysaný nápoj",
            "sejra",
            "smetánek",
        ],
    ),
    (
        Drinks,
        &[
            "amaretto",
            "bourbon",
            "brandy",
            "calvados",
            "citronáda",
            "cola",
            "džus",
            "kávový likér",
            "kofola",
            "ležák",
            "limonáda",
            "malinovka",
            "marsala",
            "minerálka",
            "minerální",
            "mošt",
            "nápoj",
            "pivo",
            "portské",
            "prosecco",
            "rum",
            "sekt",
            "sherry",
            "sirup",
            "šťáva",
            "tequila",
            "tonik",
            "vermut",
            "víno",
            "vodka",
            "voda",
            "whisky",
            "birell",
            "energy",
            "griotka",
            "koňak",
            "ledové kafe",
            "pepsi",
            "radler",
            "střik",
            "svařák",
            "tuzemák",
            "vaječňák",
            "aperol",
            "becherovka",
            "cider",
            "džusík",
            "energeťák",
            "fanta",
            "gin",
            "kola",
            "kubík",
            "jupík",
            "ledový čaj",
            "likér",
            "limča",
            "magnesia",
            "mattoni",
            "nektar",
            "pití",
            "dětské pití",
            "slivovice",
            "sprite",
            "šampaňské",
            "tonic",
            "bublinky",
            "red bull",
            "energetický",
        ],
    ),
    (
        Bakery,
        &[
            "bageta",
            "brioška",
            "buchta",
            "bulka",
            "focaccia",
            "houska",
            "chléb",
            "chlebíček",
            "knedlík",
            "koláč",
            "krutony",
            "naan",
            "panko",
            "piadina",
            "tramezzini",
            "wrap",
            "kobliha",
            "loupák",
            "muffin",
            // Bacon is "anglická", too.
            "anglický muffin",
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
            "bábovka",
            "bagetka",
            "ciabatta",
            "dalamánek",
            "dort",
            "dortík",
            "donut",
            "houstička",
            "kaiserka",
            "koblížek",
            "koláček",
            "lavaš",
            "lívanec",
            "lívance",
            "mazanec",
            "pagáč",
            "pletýnka",
            "rohlíček",
            "šáteček",
            "štola",
            "štrúdl",
            "toast",
            "větrník",
            "zákusek",
        ],
    ),
    (
        Meat,
        &[
            "bažant",
            "biftek",
            "daňčí",
            "dršťky",
            "halibut",
            "humr",
            "kančí",
            "květová špička",
            "ledvinky",
            "mořské plody",
            "mušle",
            "ossobuco",
            "pangasius",
            "platýs",
            "rib eye",
            "rumpsteak",
            "sépie",
            "srnčí",
            "štika",
            "sumec",
            "tatarák",
            "tilápie",
            "zajíc",
            "zvěřina",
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
            "čevapčiči",
            "palička",
            "hamburger",
            "husa",
            "kosti",
            "krkovička",
            "morek",
            "slepice",
            "žebírko",
            "řízeček",
        ],
    ),
    (
        Produce,
        &[
            "ananas",
            "angrešt",
            "artyčok",
            "avokádo",
            "baklažán",
            "banán",
            "batát",
            "bazalka",
            "bedly",
            "blumy",
            "bok choy",
            "borůvka",
            "brambora",
            "brokolice",
            "broskev",
            "brukev",
            "bylinky",
            "celer",
            "celerová nať",
            "černý kořen",
            "cibule",
            "cibulka",
            "citron",
            "citronová kůra",
            "citronová tráva",
            "cuketa",
            "cukrový hrášek",
            "daikon",
            "enoki",
            "grapefruit",
            "hokkaidó",
            "hrachové lusky",
            "hřiby",
            "jalapeño",
            "kadeřávek",
            "kapustička",
            "karotka",
            "kokosový ořech",
            "kopřivy",
            "kukuřice v klasu",
            "libeček",
            "liči",
            "limeta",
            "mladý špenát",
            "mučenka",
            "mungo klíčky",
            "naklíčené mungo",
            "papája",
            "petrželová nať",
            "pomerančová kůra",
            "portobello",
            "radicchio",
            "rebarbora",
            "romanesco",
            "shiitake",
            "špenátové listy",
            "šťáva z citronu",
            "šťáva z limetky",
            "štěrbák",
            "výhonky",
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
            "fík",
            "hrášek v lusku",
            "hlíva",
            "hokaido",
            "jablíčko",
            "mrkvička",
            "petrželka",
            "rajčátko",
            "salátovka",
            // Leaves for saltimbocca; the dried one says so.
            "šalvěj",
            "topinambury",
            "pytel brambor",
        ],
    ),
    (
        Frozen,
        &[
            "fazolové lusky",
            "hrášek",
            "krevety",
            "špenát",
            "pizza",
            "fazolky",
        ],
    ),
    (
        Dairy,
        &[
            "acidofilní",
            "balkán",
            "bílek",
            "brie",
            "burrata",
            "čedar",
            "cream cheese",
            "crème fraîche",
            "droždí",
            "eidam",
            "feta",
            "ghee",
            "ghí",
            "gorgonzola",
            "gouda",
            "grana padano",
            "gruyère",
            "halloumi",
            "hera",
            "hermelín",
            "lučina",
            "margarín",
            "mascarpone",
            "máslo",
            "mléko",
            "mozzarela",
            "mozzarella",
            "niva",
            "paneer",
            "parmazán",
            "parmigiano",
            "pecorino",
            "philadelphia",
            "podmáslí",
            "provolone",
            "raclette",
            "ricotta",
            "romadúr",
            "roquefort",
            "šlehačka",
            "syreček",
            "syrovátka",
            "tempeh",
            "žervé",
            "žloutek",
            "activia",
            "actimel",
            "cottage",
            "flora",
            "máselko",
            "mlíčko",
            "mlíko",
            "mozarella",
            "mozarela",
            "parmezán",
            "perla",
            "rama",
            "skyr",
        ],
    ),
    (
        Spices,
        &[
            "anýz",
            "badyán",
            "hřebíček",
            "chilli",
            "kardamom",
            "kari",
            "kmín",
            "kumín",
            "kurkuma",
            "majoránka",
            "muškát",
            "oregano",
            "pepř",
            "rozmarýn",
            "saturejka",
            "skořice",
            "sůl",
            "sumak",
            "šafrán",
            "tymián",
            "vanilka",
            "vegeta",
            "římský kmín",
        ],
    ),
    (
        Pantry,
        &[
            "agar",
            "amarant",
            "ančovičky",
            "arašídy",
            "arborio",
            "basmati",
            "brusinky",
            "bucatini",
            "bulgur",
            "buráky",
            "cannelloni",
            "citronka",
            "cizrna",
            "conchiglie",
            "cukr",
            "farfalle",
            "fettuccine",
            "flíčky",
            "fusilli",
            "harissa",
            "hoisin",
            "jíška",
            "kimchi",
            "kyselina citronová",
            "maizena",
            "makarony",
            "melasa",
            "noky",
            "orecchiette",
            "orzo",
            "pelati",
            "piniová jádra",
            "polpa",
            "ramen",
            "ravioli",
            "robi",
            "sambal",
            "spaghetti",
            "sugo",
            "tabasco",
            "tagliatelle",
            "tagliolini",
            "tapioka",
            "tarhoňa",
            "teriyaki",
            "tortiglioni",
            "udon",
            "vřetena",
            "wakame",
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
            "balsamico",
            "chia",
            "datle",
            "kolínka",
            "krupička",
            "majka",
            "polohrubá",
            "sladidlo",
            "solamyl",
            "zlatý klas",
        ],
    ),
    (Meat, &["mletý"]),
    (Drinks, &["bílé", "červené"]),
];

/// What is elsewhere when it is fresh. The word is no part of the food.
const FRESH: &[(Department, &[&str])] = &[
    (
        Produce,
        &[
            "brusinky",
            "chilli",
            "datle",
            "fazolky",
            "feferonky",
            "hrášek",
            "kukuřice",
            "kurkuma",
            "majoránka",
            "oregano",
            "rozmarýn",
            "špenát",
            "tymián",
        ],
    ),
    (Meat, &["krevety", "tuňák"]),
];

/// "Sáček jablek" is where apples are, and "palička česneku" is no drumstick. Without
/// diacritics.
const PACKED: &[&str] = &[
    "palicka", "palicky", "pytel", "pytle", "pytlik", "pytliky", "sacek", "sacky", "sitka", "sitky",
];

/// What lasts for weeks though it is among what does not.
const LASTING: &[&str] = &[
    "brambory",
    "celer",
    "cibule",
    "citron",
    "česnek",
    "dýně",
    "jablko",
    "limetka",
    "listové těsto",
    "máslo",
    "mrkev",
    "petržel",
    "pomeranč",
    "řepa",
    "sýr",
    "eidam",
    "ghee",
    "ghí",
    "gouda",
    "grana padano",
    "hera",
    "parmazán",
    "parmigiano",
    "pecorino",
    "sádlo",
    "vejce",
    "zázvor",
    "zelí",
];

struct Rule {
    food: Food,
    department: Department,
}

/// Every name in stems. They are needed for every line of every list, so they
/// are worked out once.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| rules(THINGS));
static FRESH_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| rules(FRESH));

impl Rule {
    /// Is it a food, and sold elsewhere than with meat and sausages?
    fn is_meatless_food(&self) -> bool {
        !matches!(self.department, Meat | Deli | Household | Other)
    }
}

/// The words of all the names of foods but meat, in stems, and which are such a name alone:
/// "jarní" of "jarní cibulka" is not.
static FOOD_WORDS: LazyLock<HashMap<String, bool>> = LazyLock::new(|| {
    let mut words = HashMap::new();
    for rule in RULES.iter().filter(|rule| rule.is_meatless_food()) {
        let key = rule.food.key();
        let is_alone = !key.contains(' ');
        for word in key.split(' ') {
            *words.entry(word.to_owned()).or_default() |= is_alone;
        }
    }
    words
});

fn rules(things: &[(Department, &[&str])]) -> Vec<Rule> {
    let rules = things.iter().flat_map(|(department, names)| {
        names.iter().filter_map(|name| {
            Some(Rule {
                food: Food::named(name)?,
                department: *department,
            })
        })
    });
    rules.collect()
}

/// An ice cream that only its accents tell from miso, and names are compared
/// without them.
const ICE_CREAM_LIKE_MISO: &str = "míša";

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

    /// Where the household put the thing with this key, by `Store::placements`,
    /// or else where it most likely is.
    pub fn placed(placements: &HashMap<String, String>, key: &str, name: &str) -> Self {
        let placed = placements.get(key).and_then(|code| Self::from_code(code));
        placed.unwrap_or_else(|| Self::of(name))
    }

    /// The same for food in tins and jars, where fruit and vegetables are not among the
    /// fresh ones.
    pub fn placed_in_tins(placements: &HashMap<String, String>, key: &str, name: &str) -> Self {
        match Self::placed(placements, key, name) {
            Produce if !placements.contains_key(key) => Pantry,
            department => department,
        }
    }

    /// Is it a word, in any form, of the name of some food that is sold elsewhere than with
    /// meat and sausages? And is it a name alone?
    pub fn word_of_food(word: &str) -> Option<bool> {
        FOOD_WORDS.get(&Food::named(word)?.key()).copied()
    }

    /// Does this name such a food by more than one word, "bobkový list"?
    pub fn is_food_of_words(name: &str) -> bool {
        let is_in = |food: &Food| {
            let mut rules = RULES.iter().filter(|rule| rule.is_meatless_food());
            rules.any(|rule| rule.food.words_within(food).is_some_and(|words| words > 1))
        };
        Food::named(name).as_ref().is_some_and(is_in)
    }

    /// Does food from there last for weeks in a cupboard?
    pub const fn keeps(self) -> bool {
        matches!(self, Pantry | Spices | Drinks)
    }

    /// Is it meat or fish, which is bad after a few days in the fridge, whatever it is?
    /// So is a line that names it together with another food, unless the household put
    /// it somewhere else.
    pub fn is_meat(placements: &HashMap<String, String>, key: &str, name: &str) -> bool {
        let is_placed = |key: &str, name: &str| Self::placed(placements, key, name) == Meat;
        let mut parts = name.split(" a ");
        is_placed(key, name)
            || (!placements.contains_key(key) && parts.any(|part| is_placed(&key_of(part), part)))
    }

    /// Is it meat or fish that has to thaw before it is cooked, once it is in the freezer?
    /// What is bought to be fried frozen does not.
    pub fn has_to_thaw(placements: &HashMap<String, String>, key: &str, name: &str) -> bool {
        const FRIED_FROZEN: [&str; 4] = ["prst", "nuget", "obalen", "obalovan"];
        let folded = fold(name);
        let is_fried = |word: &str| FRIED_FROZEN.iter().any(|start| word.starts_with(start));
        !folded.split(' ').any(is_fried)
            && (Self::is_meat(placements, key, name) || Self::is_bought_frozen(name))
    }

    /// Is it meat or fish that is bought frozen, by its name?
    pub fn is_bought_frozen(name: &str) -> bool {
        let is_frozen = |word: &str| {
            let word = fold(word);
            word.starts_with("mrazen") || word.starts_with("zmrazen")
        };
        let words = name.split(' ');
        let (frozen, plain): (Vec<&str>, Vec<&str>) = words.partition(|word| is_frozen(word));
        !frozen.is_empty() && Self::of(&plain.join(" ")) == Meat
    }

    /// Is it meat or fish that is smoked or pickled, by its name? It keeps for weeks.
    pub fn is_cured(name: &str) -> bool {
        const CURED: [&str; 5] = ["uzen", "surimi", "zavinac", "matjes", "nakladan"];
        let folded = fold(name);
        let is_cured = |word: &str| CURED.iter().any(|start| word.starts_with(start));
        folded.split(' ').any(is_cured)
    }

    /// Does a food from there have to be eaten in a few days? Fresh cheese does,
    /// onions do not.
    pub fn spoils(self, name: &str) -> bool {
        let lasts = || {
            let mut lasting = LASTING.iter().filter_map(|name| Food::named(name));
            Food::named(name)
                .is_some_and(|food| lasting.any(|other| other.words_within(&food).is_some()))
                && !is_fresh(name)
        };
        match self {
            Meat | Deli => true,
            Produce | Dairy => !lasts(),
            Bakery | Pantry | Spices | Frozen | Drinks | Household | Other => false,
        }
    }

    /// Where a food, or anything else that is bought, most likely is. A lemon
    /// for tea is where lemons are, but a paste for teeth and a tin for a cat
    /// are not among pastes and tins.
    pub fn of(name: &str) -> Self {
        if name.to_lowercase().starts_with(ICE_CREAM_LIKE_MISO) {
            return Frozen;
        }
        if let Some((_, department)) = unpacked(name).and_then(|name| best(&RULES, name)) {
            return department;
        }
        if is_fresh(name)
            && let Some((_, department)) = best(&FRESH_RULES, name)
        {
            return department;
        }
        let Some((words, department)) = best(&RULES, name) else {
            return Other;
        };
        match best(&RULES, head(name)) {
            Some((most, thing)) if most >= words && !matches!(department, Household | Other) => {
                thing
            }
            _ => department,
        }
    }
}

/// Do people say of it that it is fresh?
fn is_fresh(name: &str) -> bool {
    fold(name).split(' ').any(|word| word.starts_with("cerstv"))
}

/// What is in the bag, unless the bag itself is to be bought: "sáčky na led".
fn unpacked(name: &str) -> Option<&str> {
    let (bag, thing) = name.split_once(' ')?;
    let is_packed = PACKED.contains(&fold(bag).as_str()) && !head(thing).is_empty();
    is_packed.then_some(thing)
}

/// The department by the name with the most words in this one, and how many.
fn best(rules: &[Rule], name: &str) -> Option<(usize, Department)> {
    let food = Food::named(name)?;
    let mut best: Option<(usize, Department)> = None;
    for rule in rules {
        let Some(words) = rule.food.words_within(&food) else {
            continue;
        };
        if best.is_none_or(|(most, _)| words > most) {
            best = Some((words, rule.department));
        }
    }
    best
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
                    "palička česneku",
                    "paličky česneku",
                    "šalvěj",
                    "lístky šalvěje",
                    "čerstvá šalvěj",
                    "naklíčené mungo",
                    "růžičková kapusta",
                ][..],
            ),
            (
                Bakery,
                &[
                    "rohlíky",
                    "chleba",
                    "toustový chléb",
                    "houskový knedlík",
                    "ciabatta",
                    "ciabatty",
                    "lívance",
                    "anglické muffiny",
                ],
            ),
            (
                Meat,
                &[
                    "kuřecí prsa",
                    "mleté maso",
                    "hovězí na guláš",
                    "ossobuco",
                    "telecí ossobuco",
                    "treska filé",
                    "vepřová krkovice",
                    "uzený losos",
                    "paličky",
                    "kuřecí paličky na česneku",
                    "paličky na medu",
                    "kuře",
                    "pečené kuřecí stehno",
                ],
            ),
            (
                Deli,
                &[
                    "anglická",
                    "šunka",
                    "kuřecí šunka",
                    "uzené maso",
                    "párky",
                    "vlašský salát",
                    "pečené kuře",
                    "pečeného kuřete",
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
                    "Kinder mléčný řez",
                    "mléčné řezy",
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
                    "miso",
                    "miso pasta",
                    "Haribo",
                    "Kinder bueno",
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
                    "Míša",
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
                assert_eq!(Department::of(name), department, "{name}");
            }
        }
    }

    #[test]
    fn people_do_not_write_like_a_cookbook() {
        for (department, names) in [
            (
                Produce,
                "mrkvička, rajčátka, petrželka, cibuli, okurku, hokaido, batáty, ovoce dětem, \
                 zelenina na polévku, zelenina do polévky, citron do čaje, jahody na dort, \
                 sáček jablek, pytel brambor, červené zelí, sladké brambory, čerstvý špenát, \
                 špenát čerstvý, hrášek v lusku, čerstvý rozmarýn, čerstvé chilli",
            ),
            (
                Bakery,
                "chleb, tousty, rohlíčky, houstičky, bagetky, koblížky, dort, dortík, zákusky, \
                 mazanec, tvarohové koláče, chleba na topinky, croissant s čokoládou",
            ),
            (
                Meat,
                "kuře, mletý, mletý maso, krkovička, žebírka, hovězí na polévku, \
                 kuřecí na polévku, maso do polévky, kosti na vývar, čerstvé krevety",
            ),
            (
                Deli,
                "šunku, dětská šunka, šunka na pizzu, buřty, špekáčky, klobásky, vlašák, \
                 pařížský salát, paštika, vajíčková pomazánka",
            ),
            (
                Dairy,
                "mlíko, mlíčko, vajíčka, jogurtíky, zakysanka, kvasnice, droždí, tvarohový krém, \
                 čokoládový puding, mléko do kávy, smetana do kafe, jogurt s müsli, taveňák, \
                 mozarela, kynuté těsto, jogurtový nápoj, sýr na pizzu",
            ),
            (
                Pantry,
                "pudink, puding v prášku, polévka v sáčku, polévka v prášku, knedlík v prášku, \
                 bramborová kaše v sáčku, tatarka, cereálie, kafe, mletá káva, kapsle do kávovaru, \
                 přesnídávka, kapsičky, ovocné kapsičky, dětská výživa, příkrm, sunar, \
                 nemléčná kaše, křupky, brambůrky, lízátka, čokoládový krém, oříškový krém, \
                 burákové máslo, rajčata v plechovce, ananas v plechovce, tuňák ve vlastní šťávě, \
                 javorový sirup, kolínka, ozdoby na dort, červená čočka",
            ),
            (
                Spices,
                "bílý pepř, provensálské bylinky, sušený rozmarýn, mleté chilli",
            ),
            (
                Drinks,
                "minerálka, džusík, limča, kofola, ledový čaj, voda s citronem, dětské pití, \
                 červené, ovesný nápoj",
            ),
            (
                Household,
                "pleny, plenky na noc, pampersky, toaleťák, vlhčené ubrousky, kapesníčky, \
                 sprchový gel, gel na praní, kapsle na praní, prací gel, pasta na zuby, kartáček, \
                 dětský krém, krém na zadeček, šampon pro děti, ústní voda, micelární voda, \
                 pleťová voda, odličovací mléko, mycí houba, náplasti, vložky, žiletky, \
                 sáčky na svačiny, alobal, hadr na podlahu, prášek do pračky",
            ),
            (
                Other,
                "kytka, konzerva pro psa, konzerva pro kočku, kapsičky pro kočku, maso pro psa, \
                 mléko pro kočky, piškoty pro psa, stelivo",
            ),
            (
                Frozen,
                "zmrzku, nanuky, pizza, šunková pizza, špenát, rybí prsty, mražené listové těsto, \
                 ovocné knedlíky, led",
            ),
        ] {
            for name in names.split(", ") {
                assert_eq!(Department::of(name), department, "{name}");
            }
        }
    }

    #[test]
    fn recipes_have_more_than_the_usual_foods() {
        for (department, names) in [
            (
                Produce,
                "mungo klíčky, klíčky fazolí mungo, sójové klíčky, hokkaidó, dýně hokaido, \
                 celerová nať, petrželová nať, daikon, kadeřávek, čerstvé shiitake, hřiby, \
                 čerstvé hřiby, kukuřičné klasy, kukuřice v klasu, čerstvá kukuřice, \
                 cukrový hrášek, čerstvé fazolky, čerstvá kurkuma, čerstvé brusinky, limeta, \
                 citronová kůra, šťáva z citronu, jalapeño, rebarbora, baklažán, ananas, \
                 čerstvá feferonka, čerstvé chilli, čili paprička",
            ),
            (
                Bakery,
                "krutony, wrapy, naan, brioška, panko, panko strouhanka, piadina, tramezzini",
            ),
            (
                Meat,
                "rumpsteak, srnčí kýta, zvěřina, pangasius, štika, mušle, mořské plody, \
                 čerstvý tuňák, tatarák, slepice, husí stehna, bažant, daňčí hřbet, dršťky, \
                 halibut, humr, kančí na šípkové, květová špička, ledvinky, platýs, rib eye, \
                 sépie, sumec, tilápie, zajíc",
            ),
            (
                Deli,
                "sušená šunka, nakládaný hermelín, mortadella, bacon, jamón serrano, bresaola, \
                 čabajka, kabanos, roastbeef, salsiccia, škvarky, grilované kuře",
            ),
            (
                Dairy,
                "brynza, brynzu, bryndza, pecorino, pecorino romano, parmigiano reggiano, \
                 grana padano, gorgonzola, balkánský sýr, ghí, žloutky, vaječné žloutky, bílek, \
                 slepičí vejce, vepřové sádlo, husí sádlo, uzené tofu, mozzarela, paneer, \
                 philadelphia, provolone, raclette, romadúr, roquefort, syrečky, syrovátka, \
                 tempeh",
            ),
            (
                Pantry,
                "orecchiette, makarony, makaróny, fusilli, tagliatelle, spaghetti, tarhoňa, \
                 basmati, balsamikový ocet, balzamikový ocet, balsamikový krém, \
                 balzamikový krém, kokosová smetana, kokosový krém, ananas v konzervě, \
                 konzervovaný ananas, ananas ve vlastní šťávě, kousky ananasu ve vlastní šťávě, \
                 ananasový kompot, plechovka ananasu, konzervovaná rajčata, sekaná rajčata, \
                 pasírovaná rajčata, kvašené zelí, brusinky, mungo, kukuřice, tuňák, müsli, \
                 tabasco, limetková šťáva, bambusové výhonky, sušené datle",
            ),
            (
                Spices,
                "kuličky pepře, čili, čili vločky, chilli prášek, česnekový prášek, kumín, \
                 sušený zázvor, sušené chilli, sušená petrželka, fenyklové semínko, \
                 koriandrová semínka, muškátový květ, koření pěti vůní, tandoori masala, \
                 sušená šalvěj, mletá šalvěj, tymián, rozmarýn",
            ),
            (
                Frozen,
                "mražený ananas, špenátový protlak, švestkové knedlíky",
            ),
            (Drinks, "rum, marsala, portské, kávový likér, ledové kafe"),
        ] {
            for name in names.split(", ") {
                assert_eq!(Department::of(name), department, "{name}");
            }
        }
    }

    #[test]
    fn what_spoils_is_not_what_lasts() {
        let spoils = |name: &str| Department::of(name).spoils(name);
        for name in [
            "kuřecí prsa",
            "mleté maso",
            "losos",
            "šunka",
            "smetana ke šlehání",
            "čerstvý sýr",
            "tvaroh",
            "špenát čerstvý",
            "žampiony",
            "salát",
        ] {
            assert!(spoils(name), "{name}");
        }
        for name in [
            "cibule",
            "červená cibule",
            "brambory",
            "strouhaný sýr",
            "pecorino",
            "sádlo",
            "vejce",
            "máslo",
            "rýže",
            "mražený hrášek",
            "strouhanka",
            "papírové utěrky",
        ] {
            assert!(!spoils(name), "{name}");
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
                assert_eq!(Department::of(thing), *department, "{thing}");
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
