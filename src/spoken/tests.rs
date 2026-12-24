use super::*;
use crate::ingredient::parse_lines;

/// What stands under the steps of a recipe with these ingredients: "hladká mouka 300 g".
fn shown(foods: &str, steps: &str) -> Vec<String> {
    let lines = parse_lines(&foods.replace("; ", "\n"));
    let names: Vec<&str> = lines.iter().map(|line| line.name.as_str()).collect();
    let amount = |line: usize| lines[line].quantity.map(|quantity| quantity.to_string());
    // A text without diacritics is not read at all, which would hide a mistake.
    let steps = format!("{steps}\nJe hotové.");
    let spoken = spoken(&steps, &names).into_iter();
    spoken
        .flat_map(|spoken| spoken.foods)
        .filter_map(|food| Some(format!("{} {}", food.name, amount(food.line)?)))
        .collect()
}

/// Recipes that lead to a wrong amount: the ingredients, a step and what may stand there.
const TRAPS: &[(&str, &str, &[&str])] = &[
    // The noun is not the last word of the name.
    (
        "150 g cukru krupice; 50 g moučkového cukru",
        "Vejce ušlehejte s cukrem.",
        &[],
    ),
    (
        "150 g cukru krupice; 50 g moučkového cukru",
        "Posypte moučkovým cukrem.",
        &["moučkový cukr 50 g"],
    ),
    (
        "300 g mouky hladké; 50 g polohrubé mouky",
        "Mouku prosejte.",
        &[],
    ),
    (
        "300 g mouky hladké; 50 g polohrubé mouky",
        "Prosejte hladkou mouku.",
        &["mouky hladké 300 g"],
    ),
    (
        "200 ml smetany 33%; 100 g zakysané smetany",
        "Zalijte smetanou.",
        &[],
    ),
    (
        "500 ml mléka plnotučného; 200 ml kokosového mléka",
        "Přilijte mléko.",
        &[],
    ),
    ("100 g sýra eidam; 50 g sýra", "Posypte sýrem.", &[]),
    (
        "400 g rajčat krájených; 200 g cherry rajčat",
        "Přidejte rajčata.",
        &[],
    ),
    ("sůl a pepř; 5 g bílého pepře", "Dochuťte pepřem.", &[]),
    (
        "filet z lososa 400 g; 100 g uzeného lososa",
        "Lososa osolte.",
        &[],
    ),
    // A word for more kinds of food.
    (
        "400 g kuřecích prsou; 200 g mletého masa",
        "Maso nakrájejte na nudličky.",
        &[],
    ),
    (
        "400 g kuřecích prsou; 200 g mletého masa",
        "Přidejte mleté maso.",
        &["mleté maso 200 g"],
    ),
    (
        "300 g mletého hovězího; 200 g mletého masa",
        "Přidejte mleté maso.",
        &[],
    ),
    ("150 g slaniny; 500 g hovězího masa", "Maso opečte.", &[]),
    (
        "100 g parmazánu; 200 g strouhaného sýra",
        "Posypte sýrem.",
        &[],
    ),
    ("300 g mražené zeleniny; 2 mrkve", "Přidejte zeleninu.", &[]),
    ("200 g lososa; 300 g ryby", "Rybu osolte.", &[]),
    ("200 g žampionů; 20 g sušených hub", "Houby orestujte.", &[]),
    ("1 svazek bylinek; 10 g kopru", "Vmíchejte bylinky.", &[]),
    ("200 ml sójové omáčky", "Omáčku přiveďte k varu.", &[]),
    ("1 balení listového těsta", "Těsto rozválejte.", &[]),
    (
        "1 svazek jarní cibulky; 2 cibule",
        "Osmahněte cibulku.",
        &[],
    ),
    ("200 g špaget; 100 g těstovin", "Těstoviny uvařte.", &[]),
    // Another food than in the list.
    ("50 g hladké mouky", "Zahustěte kukuřičnou moukou.", &[]),
    ("50 g hladké mouky", "Přidejte mouku kukuřičnou.", &[]),
    ("3 housky", "Obalte ve strouhané housce.", &[]),
    ("1 balení sušeného droždí", "Rozdrobte čerstvé droždí.", &[]),
    ("200 ml smetany", "Místo smetany můžete použít jogurt.", &[]),
    ("100 g rýže", "Podávejte s rýží nebo s chlebem.", &[]),
    ("100 g nudlí", "Maso nakrájejte na nudle.", &[]),
    // The step says itself how much.
    ("2 vejce", "Přidejte jedno vejce.", &[]),
    ("3 vejce", "Dvě vejce rozšlehejte.", &[]),
    ("1 kg brambor", "Půl kila brambor nastrouhejte.", &[]),
    ("40 g mouky", "Přidejte zbylou mouku.", &[]),
    ("40 g mouky", "Přisypte zbývající mouku.", &[]),
    ("40 g mouky", "Část mouky si odložte.", &[]),
    ("40 g mouky", "Zahustěte trochou mouky.", &[]),
    ("40 g mouky", "Vsypte polovinu mouky.", &[]),
    ("90 g mouky", "Vsypte třetinu mouky.", &[]),
    ("40 g mouky", "Přidejte lžíci mouky.", &[]),
    ("1 svazek petrželky", "Posypte hrstí petrželky.", &[]),
    ("100 g másla", "Rozpusťte 1/2 másla.", &[]),
    ("100 g másla", "Rozpusťte 30 g másla.", &[]),
    (
        "100 g másla; 40 g mouky",
        "Přidejte 2 lžíce mouky a másla.",
        &[],
    ),
    ("40 g mouky", "Mouku přidávejte po lžících.", &[]),
    ("40 g mouky", "Z mouky dejte polovinu stranou.", &[]),
    ("4 vejce", "Vejce rozklepněte, jedno si nechte.", &[]),
    ("40 g mouky", "Podle potřeby přidejte ještě mouku.", &[]),
    ("2 cibule", "Obě cibule nakrájejte.", &[]),
    // A part of it is taken elsewhere, so nobody knows what goes in here.
    ("40 g mouky", "Vsypte mouku.\nZaprašte zbytkem mouky.", &[]),
    (
        "40 g mouky",
        "Vsypte mouku.\nNakonec přidejte lžíci mouky.",
        &[],
    ),
    // For the tin and not for the dough.
    (
        "100 g másla; 300 g mouky",
        "Formu vymažte máslem a vysypte moukou.",
        &[],
    ),
    ("50 ml oleje", "Plech potřete olejem.", &[]),
    // Twice in the list.
    (
        "100 g másla; Na omáčku:; 50 g másla",
        "Rozpusťte máslo.",
        &[],
    ),
    // More of the same kinds.
    (
        "2 papriky; 1 lžíce mleté papriky",
        "Papriku nakrájejte.",
        &[],
    ),
    (
        "50 ml oleje; 2 lžíce olivového oleje",
        "Osmahněte na oleji.",
        &[],
    ),
    (
        "150 g bílého jogurtu; 200 g jogurtu řeckého",
        "Vmíchejte jogurt.",
        &[],
    ),
    ("200 g mletého masa; 100 g uzeniny", "Maso opečte.", &[]),
    (
        "400 g krůtích prsou; 300 g kuřecích prsou",
        "Prsa osolte.",
        &[],
    ),
    (
        "100 g másla",
        "Suroviny na těsto zpracujte.\nTěsto potřete máslem.",
        &[],
    ),
    ("1 kuře; 1 l kuřecího vývaru", "Kuřecí maso oberte.", &[]),
    ("200 ml smetany; 1 šlehačka", "Přilijte smetanu.", &[]),
    ("4 brambory", "Druhou bramboru nastrouhejte.", &[]),
    (
        "100 g cukru; 1 balení vanilkového cukru",
        "Vsypte cukr.",
        &[],
    ),
    ("40 g mouky", "Přidejte další mouku.", &[]),
    ("400 g mražených malin", "Čerstvé maliny omyjte.", &[]),
    ("500 g mouky + 100 g na podsypání", "Vsypte mouku.", &[]),
    // One sentence takes a part, so nobody knows what is left for the other one.
    (
        "100 g másla; 1 cibule",
        "Povrch potřete polovinou másla.\nCibuli osmahněte na másle.",
        &["cibule 1×"],
    ),
    (
        "100 g cukru",
        "Žloutky utřete se lžící cukru.\nVsypte cukr.",
        &[],
    ),
    (
        "300 g mouky",
        "Vál poprašte hrstí mouky.\nVsypte mouku.",
        &[],
    ),
    (
        "90 g parmazánu",
        "Promíchejte s třetinou parmazánu.\nPosypte parmazánem.",
        &[],
    ),
    (
        "200 ml smetany",
        "Zalijte částí smetany.\nPřilijte smetanu.",
        &[],
    ),
    (
        "200 g sýra",
        "Posypte větší částí sýra.\nPřidejte sýr.",
        &[],
    ),
    (
        "3 vejce",
        "Smíchejte s jedním vejcem.\nVejce rozšlehejte.",
        &[],
    ),
    (
        "100 g cukru",
        "Smíchejte s polovičním množstvím cukru.\nVsypte cukr.",
        &[],
    ),
    (
        "3 vejce",
        "Potřete jedním vajíčkem.\nVejce rozšlehejte.",
        &[],
    ),
    ("2 rohlíky", "Jeden rohlík namočte.", &[]),
    ("100 g másla", "Přidejte oříšek másla.", &[]),
    ("200 ml vína", "Přilijte deci vína.", &[]),
    ("20 švestek", "Dvanáct švestek vypeckujte.", &[]),
    ("40 švestek", "Dvacet pět švestek vypeckujte.", &[]),
    (
        "300 g mouky",
        "Mouku vsypte, ale jen polovinu.\nZaprašte moukou.",
        &[],
    ),
    (
        "100 g másla",
        "Formu vymažte máslem.\nRozpusťte máslo.",
        &[],
    ),
    (
        "100 g parmazánu",
        "Vmíchejte parmazán, něco si nechte na posypání.",
        &[],
    ),
    ("4 vejce", "Na každý talíř dejte vejce.", &[]),
    (
        "1 l vývaru",
        "Podlijte sběračkou vývaru.\nPřilijte vývar.",
        &[],
    ),
    (
        "500 g mouky",
        "Mouky přidejte tolik, kolik těsto vezme.",
        &[],
    ),
    ("100 g cukru", "Cukru dejte tak akorát.", &[]),
    ("100 g parmazánu", "Parmazánu nešetřete.", &[]),
    (
        "250 ml mléka",
        "Odeberte mléko na kvásek.\nPřilijte mléko.",
        &[],
    ),
    ("300 g mouky", "Mouku napůl prosejte.", &[]),
    (
        "1 vejce",
        "Vejce vmíchejte.\nPolovinu ho si nechte na potření.",
        &[],
    ),
    ("200 g sýra", "Sýr nastrouhejte.\nPolovinu odložte.", &[]),
    ("500 g mouky", "Přidejte nemálo mouky.", &[]),
    // Words that nobody has thought of.
    ("100 g másla", "Másla přidejte flaksnu.", &[]),
    ("100 g másla", "Másla tam přidáme pořádnou flaksnu.", &[]),
    ("100 g cukru", "Cukru si nasyp kvindr do mísy.", &[]),
    (
        "100 g másla",
        "Přidejte flaksnu másla.\nRozpusťte máslo.",
        &[],
    ),
    (
        "100 g másla",
        "Přidejte másla kvindr.\nRozpusťte máslo.",
        &[],
    ),
    (
        "100 g másla; 40 g mouky",
        "Zasypte brumbem mouky a másla.\nRozpusťte máslo.",
        &[],
    ),
    (
        "100 g másla; 40 g mouky",
        "Zasypte brumbou mouky, másla a soli.\nRozpusťte máslo.",
        &[],
    ),
    (
        "400 g kuřecích prsou",
        "Kvindr masa odložte.\nPrsa osolte.",
        &[],
    ),
];

#[test]
fn a_wrong_amount_never_stands_under_a_step() {
    let mut wrong = Vec::new();
    for (foods, step, expected) in TRAPS {
        let found = shown(foods, step);
        if found != *expected {
            wrong.push(format!("{foods} | {step} => {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_text_without_diacritics_is_not_read() {
    // "Hladke" would not be seen as another kind of flour.
    let found = spoken("Pridejte hladke mouky.", &["polohrubé mouky"]);
    assert!(found.is_empty());
}

#[test]
fn a_sure_amount_stands_there() {
    for (foods, step, expected) in [
        (
            "40 g mouky",
            "Přidáme mouku a zamícháme.",
            vec!["mouka 40 g"],
        ),
        ("40 g mouky", "Mouku prosejeme.", vec!["mouka 40 g"]),
        ("40 g mouky", "Přidej mouku.", vec!["mouka 40 g"]),
        ("40 g mouky", "Přidat mouku, osolit.", vec!["mouka 40 g"]),
        (
            "40 g mouky",
            "Mouku si prosejte na vál.",
            vec!["mouka 40 g"],
        ),
        (
            "1 lžíce sladké papriky; 500 ml kuřecího vývaru; 1 kg kuřecích stehen",
            "Zasypte paprikou a zalijte vývarem, aby paprika nezhořkla.\nVraťte do ní maso.",
            vec!["sladká paprika 1 lžíce", "kuřecí vývar 500 ml"],
        ),
        (
            "40 g mouky",
            "Smažte 4 minuty z každé strany a posypte moukou.",
            vec!["mouka 40 g"],
        ),
        (
            "40 g hladké mouky",
            "Zaprašte moukou.",
            vec!["hladká mouka 40 g"],
        ),
        (
            "40 g mouky",
            "Smažte 5 minut, pak zaprašte moukou.",
            vec!["mouka 40 g"],
        ),
        (
            "40 g mouky",
            "Pečte při 180 °C půl hodiny a posypte moukou.",
            vec!["mouka 40 g"],
        ),
        (
            "40 g mouky",
            "Vařte dalších 10–15 minut a vsypte mouku.",
            vec!["mouka 40 g"],
        ),
        (
            "2 cibule; 1 mrkev",
            "1. Cibuli a mrkev nakrájejte na kostky.",
            vec!["cibule 2×", "mrkev 1×"],
        ),
        (
            "1 kg brambor",
            "Brambory nakrájejte na čtvrtky.",
            vec!["brambory 1 kg"],
        ),
        (
            "500 g mletého masa",
            "Přidejte maso.",
            vec!["mleté maso 500 g"],
        ),
        (
            "100 g sýra eidam",
            "Posypte sýrem.",
            vec!["sýra eidam 100 g"],
        ),
        (
            "200 g rýže",
            "Rýži uvařte.\nPodávejte s rýží.",
            vec!["rýže 200 g"],
        ),
        ("200 g rýže", "Podávejte s rýží.", vec!["rýže 200 g"]),
    ] {
        assert_eq!(shown(foods, step), expected, "{foods} | {step}");
    }
}

#[test]
fn a_sentence_is_found_in_the_step_it_stands_in() {
    let found = spoken(
        "1) Vsypte  mouku.\n- Krok 2: Přidejte vejce. Vařte.",
        &["mouka", "vejce"],
    );
    let texts: Vec<&str> = found.iter().map(|spoken| spoken.text.as_str()).collect();
    assert_eq!(texts, ["Vsypte mouku.", "Přidejte vejce."]);
}

#[test]
fn a_food_in_more_places_has_a_total() {
    let is_total = |steps: &str| {
        let found = spoken(steps, &["máslo", "mouka"]);
        let foods = found.iter().flat_map(|spoken| &spoken.foods);
        foods
            .map(|food| (food.line, food.is_total))
            .collect::<Vec<_>>()
    };
    assert_eq!(is_total("Rozpusťte máslo."), [(0, false)]);
    assert_eq!(
        is_total("Máslo rozpusťte. Zalijte máslem."),
        [(0, true), (0, true)]
    );
    assert_eq!(
        is_total("Máslo rozpusťte, máslem potřete těsto."),
        [(0, true)]
    );
}

/// Whole recipes with everything that may stand under their steps. All of these amounts
/// were read through; when one is missing, it is only a pity.
#[test]
fn recipes_have_only_amounts_that_are_right() {
    for recipe in include_str!("recipes.txt").lines() {
        let [foods, steps, expected] = recipe.split('|').collect::<Vec<_>>()[..] else {
            panic!("{recipe}");
        };
        let lines = parse_lines(&foods.replace("; ", "\n"));
        let names: Vec<&str> = lines.iter().map(|line| line.name.as_str()).collect();
        let found = spoken(&steps.trim().replace("; ", "\n"), &names);
        let amounts = found
            .iter()
            .flat_map(|spoken| &spoken.foods)
            .filter_map(|food| {
                let total = if food.is_total { "celkem " } else { "" };
                Some(format!(
                    "{} {total}{}",
                    food.name, lines[food.line].quantity?
                ))
            });
        let amounts: Vec<String> = amounts.collect();
        assert_eq!(amounts.join(", "), expected.trim(), "{foods} | {steps}");
    }
}

/// Of each food the form after "polovinou", after "zbylou" and a step with all of it.
const FOODS: &[(&str, &str, &str, &str)] = &[
    ("100 g másla", "másla", "máslem", "Rozpusťte máslo."),
    ("300 g mouky", "mouky", "moukou", "Vsypte mouku."),
    (
        "300 g hladké mouky",
        "hladké mouky",
        "hladkou moukou",
        "Vsypte mouku.",
    ),
    ("100 g cukru", "cukru", "cukrem", "Přidejte cukr."),
    ("3 vejce", "vajec", "vejci", "Vejce rozšlehejte."),
    ("200 ml smetany", "smetany", "smetanou", "Přilijte smetanu."),
    ("500 ml mléka", "mléka", "mlékem", "Zalijte mlékem."),
    (
        "90 g parmazánu",
        "parmazánu",
        "parmazánem",
        "Posypte parmazánem.",
    ),
    ("200 g sýra", "sýra", "sýrem", "Přidejte sýr."),
    (
        "1 kg brambor",
        "brambor",
        "bramborami",
        "Brambory oloupejte.",
    ),
    ("3 cibule", "cibule", "cibulí", "Cibuli osmahněte."),
    ("400 g rajčat", "rajčat", "rajčaty", "Přidejte rajčata."),
    ("250 g rýže", "rýže", "rýží", "Rýži uvařte."),
    (
        "500 g mletého masa",
        "mletého masa",
        "mletým masem",
        "Maso opečte.",
    ),
    (
        "200 g slaniny",
        "slaniny",
        "slaninou",
        "Slaninu nakrájejte.",
    ),
    ("100 ml oleje", "oleje", "olejem", "Osmahněte na oleji."),
    (
        "4 stroužky česneku",
        "česneku",
        "česnekem",
        "Přidejte česnek.",
    ),
    (
        "1 svazek petrželky",
        "petrželky",
        "petrželkou",
        "Posypte petrželkou.",
    ),
    ("300 ml vývaru", "vývaru", "vývarem", "Zalijte vývarem."),
    ("400 g špenátu", "špenátu", "špenátem", "Přidejte špenát."),
];

/// An amount or a part, the last ones made up.
const PARTS: &[&str] = &[
    "polovinou",
    "polovičkou",
    "půlkou",
    "třetinou",
    "čtvrtinkou",
    "částí",
    "větší částí",
    "zbytkem",
    "zbylou",
    "zbylým",
    "zbývajícím",
    "ostatním",
    "kouskem",
    "kousíčkem",
    "trochou",
    "špetkou",
    "hrstí",
    "lžící",
    "se dvěma lžícemi",
    "jedním",
    "jednou",
    "se dvěma",
    "třemi",
    "pěti",
    "jedenácti",
    "s dvaceti",
    "oříškem",
    "polovičním množstvím",
    "plátkem",
    "sklenkou",
    "deci",
    "1/2",
    "30 g",
    "flaksnou",
    "flaksnu",
    "brumbem",
    "kvindr",
    "šmudlinkou",
    "trkvicí",
    "s hromcem",
    "nádrňkem",
    "bliznostmi",
    "zbrklým",
    "mňousnou",
    "drblicemi",
    "s troma",
];

#[test]
fn a_food_taken_in_parts_never_shows_all_of_it() {
    let mut wrong = Vec::new();
    for (food, of, with, plain) in FOODS {
        let whole = shown(food, plain);
        assert_eq!(whole.len(), 1, "{food} | {plain}");
        for part in PARTS {
            for form in [of, with] {
                for steps in [
                    format!("Povrch zasypte {part} {form}.\n{plain}"),
                    format!("{plain}\nPak přidejte omáčku {part} {form} a zamíchejte."),
                    format!("Pak přidáme {part} {form}.\n{plain}"),
                    format!("Přidej {part} {form} a míchej.\n{plain}"),
                    format!("Vmíchat {part} {form}, osolit.\n{plain}"),
                    format!("Povrch si {part} {form} zasypeme.\n{plain}"),
                ] {
                    let found = shown(food, &steps);
                    if !found.is_empty() {
                        wrong.push(format!("{steps:?} => {found:?}"));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn a_recipe_that_nobody_would_write_has_no_amounts() {
    assert_eq!(spoken("Vmíchejte mouku.", &["mouka"]).len(), 1);
    assert!(spoken(&"Vmíchejte mouku. ".repeat(2_000), &["mouka"]).is_empty());
    assert!(spoken(&"Vmíchejte mouku a ".repeat(100), &["mouka"]).is_empty());
    let mut many = vec!["tapioka"; 200];
    many[0] = "mouka";
    assert_eq!(spoken("Vmíchejte mouku.", &many).len(), 1);
    many.push("tapioka");
    assert!(spoken("Vmíchejte mouku.", &many).is_empty());
}
