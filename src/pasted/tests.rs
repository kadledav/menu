use super::*;
use crate::ingredient::parse_lines;

fn taken(text: &str) -> Pasted {
    read(text).expect("a recipe")
}

/// Amount and name of every food, as the shopping would read them.
fn foods(found: &Pasted) -> Vec<String> {
    let shown = |line: crate::ingredient::Ingredient| {
        let quantity = line.quantity.map(|quantity| format!("{quantity} "));
        quantity.unwrap_or_default() + &line.name
    };
    let lines = parse_lines(&found.ingredients);
    lines.into_iter().map(shown).collect()
}

fn facts_of(found: &Pasted) -> (Option<&str>, Option<u32>, Option<u32>) {
    (found.name.as_deref(), found.servings, found.minutes)
}

#[test]
fn a_page_with_bullets_and_titles() {
    let found = taken(
        "Zapečené lilky s mletým masem\n\
         \n\
         Rychlá večeře, kterou máme rádi hlavně v létě.\n\
         Doba přípravy: 25 minut\n\
         Doba pečení: 30–40 minut\n\
         \n\
         Ingredience (4 porce)\n\
         • 2 lilky\n\
         • 1 lžíce olivového oleje\n\
         Na směs:\n\
         • 500 g mletého masa\n\
         • 2–3 stroužky česneku\n\
         • sůl a pepř podle chuti\n\
         Na přílohu:\n\
         • 300 g rýže\n\
         • petrželka na ozdobu\n\
         \n\
         Postup:\n\
         1. Lilky rozkrojte.\n\
         2. Maso orestujte 10 minut.\n\
         \n\
         Diskuze (3)\n\
         Moc dobré, děkuji.",
    );
    assert_eq!(
        facts_of(&found),
        (Some("Zapečené lilky s mletým masem"), Some(4), Some(65))
    );
    assert_eq!(
        foods(&found),
        [
            "2× lilky",
            "1 lžíce olivového oleje",
            "500 g mletého masa",
            "3 stroužky česneku",
            "sůl a pepř",
            "300 g rýže",
            "petrželka",
        ]
    );
    assert!(found.ingredients.contains("Na směs:\n"));
    assert_eq!(
        found.steps,
        "1. Lilky rozkrojte.\n2. Maso orestujte 10 minut."
    );
    assert!(found.is_whole);
}

#[test]
fn a_table_with_tabs() {
    let found = taken(
        "Hrachová polévka\n\
         Počet porcí: 6\n\
         Suroviny\n\
         250 g\tpůlený hrách\n\
         1 ks\tcibule\n\
         1,5 l\tvývar\n\
         1/2 lžičky\tmajoránka\n\
         \tsůl\n\
         Příprava\n\
         Hrách namočte přes noc.\n\
         Druhý den ho uvařte ve vývaru.",
    );
    assert_eq!(facts_of(&found), (Some("Hrachová polévka"), Some(6), None));
    assert_eq!(
        foods(&found),
        [
            "250 g půlený hrách",
            "1× cibule",
            "1,5 l vývar",
            "½ lžičky majoránka",
            "sůl"
        ]
    );
    assert_eq!(found.steps.lines().count(), 2);
}

#[test]
fn amounts_after_the_names() {
    let found = taken(
        "SUROVINY:\n\
         mouka 200 g\n\
         mléko – 250 ml\n\
         vejce: 2 ks\n\
         olej na smažení\n\
         cukr (1 lžíce)\n\
         \n\
         POSTUP:\n\
         Vše smícháme a smažíme tenké palačinky.",
    );
    assert_eq!(facts_of(&found), (None, None, None));
    assert_eq!(
        foods(&found),
        [
            "200 g mouka",
            "250 ml mléko",
            "2× vejce",
            "olej",
            "1 lžíce cukr"
        ]
    );
}

#[test]
fn cells_on_lines_of_their_own() {
    let amount_first = taken(
        "Kuře na kari\n\
         Porce\n\
         4\n\
         Čas přípravy\n\
         45 minut\n\
         Ingredience\n\
         600 g\n\
         kuřecí prsa\n\
         2 lžíce\n\
         kari koření\n\
         sůl\n\
         1 ks\n\
         cibule\n\
         Postup přípravy\n\
         1\n\
         Maso nakrájejte na kostky.\n\
         2\n\
         Orestujte ho s cibulí.",
    );
    assert_eq!(
        facts_of(&amount_first),
        (Some("Kuře na kari"), Some(4), Some(45))
    );
    assert_eq!(
        foods(&amount_first),
        [
            "600 g kuřecí prsa",
            "2 lžíce kari koření",
            "sůl",
            "1× cibule"
        ]
    );
    assert_eq!(
        amount_first.steps,
        "Maso nakrájejte na kostky.\nOrestujte ho s cibulí."
    );

    let name_first = taken(
        "Ingredience\nkuřecí prsa\n600 g\nsůl\ncibule\n1 ks\nPostup\nMaso nakrájejte na kostky.",
    );
    assert_eq!(
        foods(&name_first),
        ["600 g kuřecí prsa", "sůl", "1× cibule"]
    );
}

#[test]
fn a_list_with_commas() {
    let found = taken(
        "Suroviny na 2 porce: 200 g špaget, 2 stroužky česneku, chilli, olivový olej, \
         hrst petrželky, nasekané nadrobno\n\
         Postup: Špagety uvařte. Česnek opečte na oleji a promíchejte se špagetami.",
    );
    assert_eq!(found.servings, Some(2));
    assert_eq!(
        foods(&found),
        [
            "200 g špaget",
            "2 stroužky česneku",
            "chilli",
            "olivový olej",
            "1 hrst petrželky"
        ]
    );
    assert!(found.steps.starts_with("Špagety uvařte. Česnek"));
}

#[test]
fn no_titles_but_a_gap_and_sentences() {
    let found = taken(
        "Bramborové placky\n\
         \n\
         1 kg brambor\n\
         2 vejce\n\
         4 lžíce hladké mouky\n\
         majoránka\n\
         sůl, pepř\n\
         \n\
         Brambory oloupeme a nastrouháme.\n\
         Přidáme vejce, mouku a koření.\n\
         Smažíme na oleji dozlatova.",
    );
    assert_eq!(found.name.as_deref(), Some("Bramborové placky"));
    assert_eq!(
        foods(&found),
        [
            "1 kg brambor",
            "2× vejce",
            "4 lžíce hladké mouky",
            "majoránka",
            "sůl",
            "pepř"
        ]
    );
    assert_eq!(found.steps.lines().count(), 3);
    assert!(found.is_whole);
}

#[test]
fn numbered_steps_right_after_the_ingredients() {
    let found = taken(
        "- 4 plátky lososa\n- 1/2 citronu\n- kopr dle chuti\n1. Lososa osušte\n2. Pečte 15 minut",
    );
    assert_eq!(found.name, None);
    assert_eq!(foods(&found), ["4 plátky lososa", "½× citronu", "kopr"]);
    assert_eq!(found.steps, "1. Lososa osušte\n2. Pečte 15 minut");
}

#[test]
fn unusual_amounts() {
    let found = taken(
        "Pro 4 osoby\n\
         Budeme potřebovat:\n\
         cca 300 g hub\n\
         asi 1 dcl bílého vína\n\
         1½ lžíce másla\n\
         půl hrnku smetany\n\
         2 - 3 snítky tymiánu\n\
         1 polévková lžíce škrobu\n\
         200 ml (1 kelímek) smetany ke šlehání\n\
         1 sáček vanilkového cukru\n\
         špetka soli\n\
         strouhaný parmazán (není nutné)\n\
         pepř dle potřeby\n\
         Jak na to:\n\
         Houby očistěte.",
    );
    assert_eq!(found.servings, Some(4));
    assert_eq!(
        foods(&found),
        [
            "300 g hub",
            "100 ml bílého vína",
            "1½ lžíce másla",
            "½ hrnku smetany",
            "3 snítky tymiánu",
            "1 lžíce škrobu",
            "200 ml smetany ke šlehání",
            "1 sáček vanilkového cukru",
            "špetka soli",
            "strouhaný parmazán",
            "pepř",
        ]
    );
}

#[test]
fn parts_of_a_cake_and_what_is_said_of_the_food() {
    let found = taken(
        "Švestkový koláč\n\
         Ingredience pro těsto\n\
         300 g polohrubé mouky + na vysypání\n\
         1 vejce + 1 žloutek\n\
         Na drobenku\n\
         100 g másla, pokojové teploty\n\
         Na posypání: 2 lžíce moučkového cukru\n\
         Pracovní postup\n\
         Těsto vypracujte a nechte odpočinout.",
    );
    assert_eq!(found.name.as_deref(), Some("Švestkový koláč"));
    assert_eq!(
        foods(&found),
        [
            "300 g polohrubé mouky",
            "1× vejce",
            "1× žloutek",
            "100 g másla",
            "2 lžíce moučkového cukru",
        ]
    );
    assert!(found.ingredients.starts_with("Ingredience pro těsto\n"));
    assert!(found.ingredients.contains("Na drobenku\n"));
}

#[test]
fn signs_of_other_places() {
    let found = taken(
        "## Čočka na kyselo\r\n\r\n**Suroviny**\r\n* 400 g čočky\r\n☐ 2 lžíce octa\r\n\
         ✓ 1 cibule\r\n[ ] vejce (na podávání)\r\n\r\n### Postup\r\n\
         1) Čočku uvařte do měkka.\r\n2) Přidejte ocet.",
    );
    assert_eq!(found.name.as_deref(), Some("Čočka na kyselo"));
    assert_eq!(
        foods(&found),
        ["400 g čočky", "2 lžíce octa", "1× cibule", "vejce"]
    );
    assert_eq!(found.steps.lines().count(), 2);
}

#[test]
fn steps_before_the_ingredients_and_what_stands_below() {
    let found = taken(
        "Postup\n\
         Suroviny smíchejte v míse.\n\
         Příprava trvá chvíli.\n\
         Pečte na 180 °C 20 minut.\n\
         Ingredience\n\
         250 g tvarohu\n\
         2 vejce\n\
         Nutriční hodnoty\n\
         Energie 250 kcal\n\
         Podobné recepty\n\
         Tvarohové knedlíky",
    );
    assert_eq!(found.steps.lines().count(), 3);
    assert_eq!(foods(&found), ["250 g tvarohu", "2× vejce"]);
}

#[test]
fn a_part_of_a_recipe_is_not_a_whole_one() {
    // Only ingredients. The first of them is no name of the dish.
    let found = taken("Cibule\n500 g mouky\nsůl");
    assert_eq!((found.name.as_deref(), found.is_whole), (None, false));
    assert_eq!(foods(&found), ["Cibule", "500 g mouky", "sůl"]);
    let found = taken("Ingredience (4 porce)\n500 g mouky\n2 vejce");
    assert_eq!((found.servings, found.is_whole), (Some(4), false));
    // Only steps, one of them about portions.
    let found = taken("Maso nakrájejte na kostky.\nRozdělte ho na 4 porce a osolte.");
    assert_eq!((found.servings, found.is_whole), (None, false));
    assert_eq!(found.steps.lines().count(), 2);
    assert!(found.ingredients.is_empty());
    for nothing in ["", " \n\n", "•\n-"] {
        let found = taken(nothing);
        assert!(found.ingredients.is_empty() && found.steps.is_empty());
    }
}

#[test]
fn signs_and_numbers_before_a_line_are_no_part_of_it() {
    let found = taken(
        "🥞 Palačinky\n🛒 Suroviny:\n🍅 400 g rajčat\n1. ½ l mléka\n2. 125 g másla\n3) 3 vejce\n4. sůl\n\
         👩‍🍳 Postup:\n1. Vše smíchejte.",
    );
    assert_eq!(found.name.as_deref(), Some("Palačinky"));
    let expected = [
        "400 g rajčat",
        "500 ml mléka",
        "125 g másla",
        "3× vejce",
        "sůl",
    ];
    assert_eq!(foods(&found), expected);
    assert_eq!(found.steps, "1. Vše smíchejte.");
}

#[test]
fn a_name_right_above_the_foods_is_no_food() {
    let found = taken("Palačinky\n3 vejce\n200 g mouky\nVše dobře smíchejte a usmažte.");
    assert_eq!(found.name.as_deref(), Some("Palačinky"));
    assert_eq!(foods(&found), ["3× vejce", "200 g mouky"]);
    for food in ["Sůl", "Cibule", "pasta"] {
        let found = taken(&format!(
            "{food}\n3 vejce\n200 g cukru\nVše dobře smíchejte a usmažte."
        ));
        assert_eq!(found.name, None, "{food}");
        assert_eq!(found.food_count, 3, "{food}");
    }
}

#[test]
fn a_sentence_after_the_foods_is_a_step() {
    let found = taken("Palačinky\n3 vejce\n200 g mouky\nsůl a pepř.\nPřidáme mouku.\nSmažte.");
    assert_eq!(foods(&found), ["3× vejce", "200 g mouky", "sůl a pepř"]);
    assert_eq!(found.steps, "Přidáme mouku.\nSmažte.");
    let found = taken("Suroviny:\n1️⃣ 500 g hovězího\n2️⃣ 2 cibule\nCibuli osmahněte.\n");
    assert_eq!(foods(&found), ["500 g hovězího", "2× cibule"]);
    assert_eq!(found.steps, "Cibuli osmahněte.");
}

#[test]
fn of_two_recipes_the_first_one_is_taken() {
    let one = "Lívance\nSuroviny:\n2 vejce\nPostup:\nUsmažte je.";
    let found = taken(&format!(
        "{one}\n\nKaše\nPrísady:\n1 l mléka\nPríprava:\nUvařte ji.\nČas: 5 minut"
    ));
    assert!(found.is_first_only);
    assert_eq!(found.minutes, None);
    assert_eq!(found.name.as_deref(), Some("Lívance"));
    assert_eq!(foods(&found), ["2× vejce"]);
    assert_eq!(found.steps, "Usmažte je.");
    // The cream is a part of the same one.
    let found = taken(&format!(
        "{one}\nSuroviny na krém:\n1 l mléka\nPostup:\nUvařte ho."
    ));
    assert!(!found.is_first_only);
    assert_eq!(foods(&found), ["2× vejce", "1 l mléka"]);
}

#[test]
fn a_time_inside_the_steps_stays_there() {
    let found = taken("Suroviny:\n1 kg masa\nPostup:\nMaso osolte.\nPečení: 40 minut\nPodávejte.");
    assert_eq!(found.minutes, None);
    assert_eq!(found.steps, "Maso osolte.\nPečení: 40 minut\nPodávejte.");
}

#[test]
fn a_text_too_long_for_a_recipe_is_not_read() {
    assert!(read(&"a".repeat(LONGEST_TEXT + 1)).is_none());
    assert!(read(&"a\n".repeat(MOST_LINES + 1)).is_none());
    // One very long line is no reason to stop.
    let found = taken(&format!("Suroviny:\n{}", "asi ".repeat(14_000)));
    assert!(found.food_count <= 1);
}

#[test]
fn the_way_to_the_page_is_no_name() {
    for path in ["Recepty » Polévky", "Domů › Hlavní jídla › Kuře"] {
        let recipe = format!("{path}\nKulajda\nIngredience\n1 l vody\n4 vejce\nPostup\nUvařte.");
        assert_eq!(taken(&recipe).name.as_deref(), Some("Kulajda"), "{path}");
        let recipe = format!("{path}\nIngredience\n1 l vody\n4 vejce\nPostup\nUvařte.");
        assert_eq!(taken(&recipe).name, None, "{path}");
        // Without titles it is no food either.
        let recipe = format!("{path}\nKulajda\n1 l vody\n4 vejce\n1. Uvařte vodu.");
        let found = taken(&recipe);
        assert_eq!(found.name.as_deref(), Some("Kulajda"), "{path}");
        assert_eq!(foods(&found), ["1 l vody", "4× vejce"], "{path}");
    }
}
