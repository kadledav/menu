use std::collections::HashSet;

use jiff::ToSpan;
use serde_json::json;

use super::*;
use crate::changes;
use crate::changing::{change, put_back};
use crate::hurry::{Found, Hurry, Instead, find_quick};
use crate::moving::{Move, Shown, make_way, move_dinner};
use crate::planner::{
    DayChange, DayView, FillDay, FillRequest, SuggestRequest, change_day, fill, find, revision,
    suggest, view,
};
use crate::store::{MealData, PlanDay, Twice, Who};
use crate::swapping::swaps;
use crate::three;
use crate::walk::{self, WalkDay};

/// Wednesday.
const TODAY: Date = jiff::civil::date(2026, 12, 23);

struct Home(Store);

impl Home {
    fn new() -> Self {
        Self(Store::in_memory().expect("in-memory database"))
    }

    fn knows(&self, name: &str, ingredients: &str) -> i64 {
        self.knows_for(name, ingredients, 30)
    }

    fn knows_for(&self, name: &str, ingredients: &str, minutes: u32) -> i64 {
        self.0
            .add_meal(&MealData {
                name: name.to_owned(),
                servings: 4,
                minutes: Some(minutes),
                kids_eat: true,
                ingredients: ingredients.to_owned(),
                steps: String::new(),
            })
            .expect("added")
    }

    fn has(&self, id: i64) -> HasMeat {
        has_meat(&self.0.meal(id).expect("a meal"), &HashMap::new())
    }

    /// Of a dinner that is made of this.
    fn has_in(&self, ingredient: &str) -> HasMeat {
        let id = self.knows(
            &format!("Večeře {}", self.0.counts().expect("counts").meals),
            ingredient,
        );
        self.has(id)
    }

    fn plan(&self, offset: i32, meal_id: i64) {
        let date = TODAY + offset.days();
        self.0
            .set_day(&PlanDay {
                date,
                who: Who::Two,
                meal_id: Some(meal_id),
                revision: self.shown(offset).revision,
                portions: None,
                twice: Twice::No,
            })
            .expect("planned");
    }

    fn shown(&self, offset: i32) -> Shown {
        let date = TODAY + offset.days();
        Shown {
            date,
            revision: revision(find(&self.0.plan().expect("a plan"), date)),
        }
    }

    fn day(&self, offset: i32) -> DayView {
        view(
            &self.0,
            &self.0.plan().expect("a plan"),
            TODAY + offset.days(),
        )
        .expect("a day")
    }

    fn meal_on(&self, offset: i32) -> Option<i64> {
        self.day(offset).meal.map(|meal| meal.id)
    }

    /// Said on a phone. What was refused comes back.
    fn say(&self, offset: i32, is_on: bool, mark: &str) -> Vec<String> {
        let sent = json!({
            "id": mark, "kind": "meatless", "date": TODAY + offset.days(), "is_on": is_on,
        });
        let refused = changes::make(&self.0, vec![sent], TODAY).expect("made");
        refused.into_iter().map(|refused| refused.message).collect()
    }

    fn ask(&self, offset: i32) -> SuggestRequest {
        SuggestRequest {
            date: TODAY + offset.days(),
            who: Who::Two,
            max_minutes: None,
            prefer_at_home: false,
            use_up: false,
            new_dishes: false,
            exclude: HashSet::new(),
            is_meatless: None,
        }
    }
}

/// Every place on the scale of chance.
fn chances() -> impl Iterator<Item = f64> {
    (0..50).map(|step| f64::from(step) / 50.0)
}

#[test]
fn meat_is_known_under_all_its_names() {
    let home = Home::new();
    for food in [
        "600 g kuřecí prsa",
        "mleté maso",
        "1 kg bůček",
        "200 g mražené kuřecí nugety",
        "4 plátky šunky",
        "2 klobásy",
        "300 g uherák",
        "zelí s uzeným",
        "600 g losos",
        "1 balení rybí prsty",
        "2 lžíce rybí omáčka",
        "1 lžíce worcestrová omáčka",
        "3 ančovičky",
        "200 g krevety",
        "1 l hovězí vývar",
        // It may be of anything.
        "1 l vývar",
        "1 kostka bujónu",
        "vývar (nejlépe hovězí)",
        "1 l kuřecí nebo zeleninový vývar",
        "1 l zeleninový nebo kuřecí vývar",
        "4 plátky želatiny",
        "aspik",
        "2 lžíce sádlo",
        "husí sádlo",
        "200 g tofu/krevety",
        "200 g tofu nebo kuřecí prsa",
        "400 g špagety (se slaninou)",
        "drůbeží játra",
        "300 g teletina",
    ] {
        assert_eq!(home.has_in(food), HasMeat::Yes, "{food}");
    }
}

/// Everyday words, of which some are in no list of ours.
const MAY_BE_MEAT: &str = "párečky, šunčička, uzená žebra, uzené bez kosti, uzeniny, ražniči, čevabčiči, boloňská omáčka, \
    salsiccia, lančmít, nugetky, carpaccio, sardelky, rybičky, kimči, gulášová polévka, zeleninové \
    kuřecí nudličky, panceta, čabajka, merguez, bratwurst, kaiserka, flákota, vnitřnosti, \
    debrecínská pečeně, cikánská pečeně, kuřecí, kuřátko, kuřecí nudličky, kuřecí špalíčky, kuřecí \
    stehýnka, kuřecí křidélka, kuřecí prsíčka, kuřecí plátky, kuřecí roláda, kuřecí kousky, \
    drůbeží směs, krůtí šunka, krůtí prsa, krůta, kachní stehno, kachní prsa, kachna, kachnička, \
    husí stehna, husa, husička, slepice, slepička, polévková slepice, kohout, perlička, křepelka, \
    bažant, divočák, kančí guláš, srnčí hřbet, jelení maso, daňčí kýta, zvěřina, zvěřinové ragú, \
    zajíc na smetaně, králík, králičí stehna, králíček, jehněčí kotletky, jehněčí, jehně, skopové, \
    kozí maso, kůzle, kůzlečí, hovězí, hovězí zadní, hovězí přední, hovězí nudličky, hovězí \
    roštěná, hovězí hrudí, hovězí líčka, hovězí oháňka, oháňka, líčka, líčko, veverka, veverka \
    hovězí, falešná svíčková, svíčková, pravá svíčková, loupaná plec, telecí, telecí líčka, \
    vepřové, vepřová krkovička, vepřová kýta, vepřové koleno, vepřové ouško, vepřové nožičky, \
    prasečí ocásek, paštika, paštička, játrová paštika, játrové knedlíčky, játrovka, játra, \
    jatýrka, ledvinky, srdíčka, kuřecí srdíčka, srdce, žaludky, kuřecí žaludky, plíčky, plíčky na \
    smetaně, jazyk, hovězí jazyk, mozeček, dršťky, dršťková polévka, dršťkovka, tlačenka, \
    jitrnice, jitrničky, jelítka, jelito, prejt, ovar, ovarová kolena, zabijačková polévka, \
    zabíjačkový guláš, prdelačka, škvarky, škvarečky, škvarková pomazánka, sádlo, sádlo se \
    škvarky, husí sádlo, slanina, slaninka, anglická slanina, anglická, bůček, bůček s kostí, \
    špek, špeček, špíčky, prosciutto, prosciutto crudo, parmská šunka, schwarzwaldská šunka, \
    serrano, jamón, bresaola, pancetta, speck, guanciale, nduja, mortadela, gothaj, junior, točený \
    salám, turistický salám, turisťák, salámek, poličan, herkules, paprikáš, lovecký salám, \
    lovečák, vysočina, trvanlivý salám, kabanos, kabanosy, klobása, klobásky, klobásky na gril, \
    vinná klobása, vinný střik klobása, čabaj, chorizo, chorizo pikantní, párek, párky, vídeňské \
    párky, frankfurtské párky, debrecínky, debrecínka, debrecínské párky, špekáčky, špekáčky na \
    oheň, buřty, buřt, utopenci, utopenec, sekaná, domácí sekaná, karbanátky, karbanátek, fašírky, \
    holandský řízek, řízky, vídeňský řízek, smažený řízek, řízečky, šnicl, kordonbleu, cordon \
    bleu, masové kuličky, masové koule, mleté, mletého masa, mixované mleté, směs na sekanou, \
    burger, hamburger, cheeseburger, hotdog, párek v rohlíku, kebab, gyros, gyrosové maso, \
    souvlaki, špíz, steak, steaky, flank steak, flap steak, rib eye, ribeye, t-bone, tomahawk, \
    rumpsteak, entrecôte, hanger, picaňa, picanha, brisket, trhané vepřové, trhané maso, trhané, \
    pulled pork, tatarák, tataráček, biftek, bifteček, tatarský biftek, roštěnka, roštěná, \
    roštěnec, kotleta, kotlety, krkovice, krkovička, žebírka, žebra, panenka, pečeně, pečínka, \
    pečené koleno, koleno, ossobuco, kližka, klíška, husička hovězí, plec, plecko, kýta, hřbet, \
    ořez, kosti, morkové kosti, morek, špikovaná, holoubátko, holub, ragú, boloňské ragú, masox, \
    bujón, vývar, silný vývar, demi glace, želatina, marshmallow, losos, lososek, lososí hřbet, \
    uzený losos, filet z lososa, rybí filé, filé, treska, tresčí játra, tresčí filé, pangasius, \
    tilapie, kapr, kapří hranolky, kapří polévka, pstruh, pstruzi, candát, štika, sumec, sumečci, \
    úhoř, uzený úhoř, makrela, makrela v oleji, sardinky, sardinky v oleji, sardele, ančovičky, \
    ančovičková pasta, sleď, sledě, slanečci, slaneček, zavináče, zavináč, rolmops, matjesy, \
    matjes, tuňák, tuňák v konzervě, tuňáková pomazánka, rybí pomazánka, rybí prsty, rybí salát, \
    krevety, krevetky, krevetové chipsy, garnáty, humr, rak, raci, langusta, krab, krabí tyčinky, \
    surimi, kalamáry, kalamárky, chobotnice, chobotničky, sépie, olihně, slávky, mušle, ústřice, \
    hřebenatky, kaviár, jikry, mořské plody, směs mořských plodů, plody moře, rybí omáčka, \
    ústřicová omáčka, worcestrová omáčka, worcester, dashi, bonito, hlemýždi, šneci, šnečci, \
    halušky se škvarkama, polévka s játrovými knedlíčky, pomazánka z tuňáka, rybičková pomazánka, \
    směs na čínu, vepřo knedlo zelo, moravský vrabec, moravští vrabci, španělský ptáček, španělští \
    ptáčci, ptáčky, katův šleh, segedínský guláš, guláš, gulášek, gulášová, svíčková na smetaně, \
    koprovka s masem, uzené, uzené maso, uzené s paprikou, uzená krkovice, uzená kýta, uzené \
    koleno, uzený bok, uzený bůček, uzená slanina, uzená šunka, uzené maso se sýrem, uzené a sýr, \
    uzená rolka, moravské uzené, kousek uzeného, zelí s uzeným, uzenka, uzenky, kolínko uzené, \
    bílá klobása, sýrová klobása, bramborový guláš s párkem, sýrové párky, párky se sýrem, houbové \
    ragú s masem, zeleninový kebab s kuřecím, zeleninové burgery nebo hovězí, veganské kuřecí, \
    sójové kuřecí, kuřecí tofu, bezmasý vepřový řízek, hovězí tofu, čočka s klobásou, čočka na \
    kyselo s vejcem a párkem, fazole s uzeninou, fazole s bacon, bekon, bejkon, spam, luncheon \
    meat, luncheonmeat, vepřová konzerva, masová konzerva, konzerva, masová směs, mražená směs, \
    směs, maso, masíčko, masko, libové maso, libové, bezlepkové uzeniny, párkový salát, vlašský \
    salát, salám nebo sýr, kuřecí/tofu, sýr a šunka, toast se šunkou, chlebíčky, chlebíčky se \
    šunkou, šunkafleky, šunkofleky, flíčky s uzeným, pizza salámová, pizza šunková, rizoto s \
    kuřecím, kapsa plněná, kuře gong bao, čína, kung pao, bitky, bitek, závitky, závitek, \
    španělský závitek, roláda, nádivka, sviečková, bravčové, klobáska, slaninkové kostičky, \
    kostičky slaniny, sulc, huspenina, rosol, pudink z krve, krev, krvavé jelito, kraví žaludek, \
    velikonoční hlavička, hlavičková, jehněčí hlava, husí krky, krky, kuřecí krky, skelety, kuřecí \
    skelet, kuřecí hřbety, morčacia šunka, pršut, bílkovinová klobása, grilovačka, grilovací \
    klobása, mix grill, steakové koření s masem, dvojitý hamburger se sýrem, s kuřátkem, kuřátka, \
    plněné kuřátko, kuřecím vývarem, masíčka, masový bujón, masový vývar, masová omáčka, omáčka s \
    masem, zálivka s ančovičkami, těstoviny s ančovičkou, rajčata se sardelkami, rajčatová omáčka \
    s masem, tortellini s masem, tortellini se šunkou, ravioli s masem, ravioli plněné masem, \
    pelmeně, pirohy s masem, pirožky s masem, wonton, gyoza, gyoza s vepřovým, jarní závitky, \
    knedlíčky z jater, játrové knedlíky, knedlíky plněné uzeným, bramborové knedlíky plněné uzeným \
    masem, špekové knedlíky, škvarkové placky, škvarkové pagáče, slaninový chléb, párek v těstě, \
    zapečený toast se salámem, chléb se sádlem, chléb se škvarkovým sádlem, topinky s masovou \
    směsí, bageta s tuňákem, sýr a salám, olivy s ančovičkami, olivy plněné ančovičkou, hranolky a \
    kuřecí stripsy, stripsy, stripsky, kuřecí stripsy, kuřecí minutky, kuřecí medailonky, \
    medailonky, vepřové medailonky, medailonky z panenky, filet mignon, fileta, filety, rybí \
    filety, rybí tyčinky, treskové filety, tresčí hranolky, lososové filety, lososová pomazánka, \
    lososový tatarák, tataráček z lososa, tuňákový salát, salát z krevet, krevetový koktejl, \
    krevetová pasta, rybí kostky, rybí vývar, rybí pasta, kari pasta s krevetami, garnátky, \
    langustiny, kalamari, ikura, tobiko, unagi, kani, anchovies, anchois, sprats, herinek, herynk, \
    matjes filety, uzenáč, uzenáče, uzené sprotky, uzené rybičky, uzený tuňák, uzená treska, uzené \
    kuře, uzené kuřecí prso, uzený krocan, uzené krůtí, uzený jazyk, uzené žebro, uzená vepřová \
    žebra, uzený ovčí sýr a šunka, uzené párky, uzené klobásy, uzená paprika a chorizo, \
    soppressata, mortadella, finocchiona, lardo, capicola, coppa, wurst, currywurst, leberkäse, \
    leberwurst, weisswurst, knackwurst, frankfurter, landjäger, kaisersemmel se šunkou, kaiserka \
    se šunkou, haggis, black pudding, šunkový nářez, masový nářez, nářez, obložená mísa, mix \
    uzenin, uzeninový talíř, turistický, selský salám, lovecký, paprikový salám, paprikáš z \
    kuřete, csabai, klobásový guláš, debrecínský guláš, maďarský guláš, perkelt, pörkölt, tokáň, \
    sekaná svíčková, svíčkový řez, roštěnky, roštěnky na pivě, rump steak, striploin, sirloin, t \
    bone steak, chateaubriand, osso buco, flat iron, pastrami, corned beef, roast beef, hovězí \
    konzerva, vepřový bok, vepřový ořez, hovězí ořez, mletá krůta, mleté hovězí, mleté vepřové, \
    mleté kuřecí, mletý losos, mleté jehněčí, sekaná z krůtího, sekané maso, sekaná šunka, trhaná \
    kachna, trhané kuřecí, trhaný bůček, krájená šunka, sušené maso, sušené hovězí, beef jerky, \
    jerky, sušená šunka, sušený bonito, sušené krevety, bonito vločky, kostní vývar, morkový \
    vývar, vývar z kostí, vývar z kachny, vývar z ryb, silný hovězí vývar, kuřecí bujón v kostce, \
    hovězí bujón, slepičí vývar, slepičí polévka, slepičí, husí stehno, husí krev, husí játra, \
    foie gras, kachní játra, drůbeží játra, drůbeží vnitřnosti, drůbky, drůbková polévka, kaldoun, \
    bujón z husy, pomazánka z uzeného, pomazánka se šunkou, játrová pomazánka, sardinková \
    pomazánka, kachní rillettes, rillettes, terina, galantina, kuřecí galantina, aspikový rosol, \
    masový aspik, želatinové plátky, želé z kostí, vepřové sádlo, škvařené sádlo, hovězí lůj, \
    kachní tuk, husí tuk, vepřová kůže, kůže, kůžičky, chicharron, ouška vepřová, vepřové nožky, \
    rypáček, ocásek, ocásky, bůčkový závitek, bůčková roláda, roláda z krůtího, kuřecí závitky, \
    hovězí závitky, hovězí ptáček, masové závitky, plněné papriky masem, plněná paprika s masem, \
    zelné závitky s masem, holoubky, lasagne s boloňskou, boloňské lasagne, masové kuličky v \
    omáčce, köttbullar, frikadely, fricadelle, kofty, köfte, adana kebab, döner, shoarma, šavarma, \
    shawarma, kuřecí satay, satay, teriyaki kuře, kung pao kuře, sweet and sour chicken, peking \
    duck, duck, turkey, bacon bits, bacon chips, lamb chops, pork belly, pork, beef, ham, \
    sausages, salami, salame, tuna, salmon, cod, prawns, shrimps, squid, mussels, zvěřinová \
    paštika, zaječí paštika, srnčí ragú, jelení guláš, divočina, divoké prase, nutrie, klokaní \
    steak, pštrosí steak, bizoní steak, koňské maso, koňský salám, žabí stehýnka, hlemýždě, šnečí \
    kaviár, zeleninový salát s kuřecím, zeleninový salát s tuňákem, zeleninový vývar s masem, \
    veganský burger se slaninou, sójová omáčka s krevetami, tofu se slaninou, čočková polévka s \
    párkem, čočková polévka s klobásou, fazolová polévka s uzeným, hrachovka s uzeninou, \
    bramboráky s uzeným, bramborák plněný masem, květák se slaninou, brokolice s kuřecím, špenát \
    se slaninou, špenát a uzené, rýže s kuřecím masem, rýže s mletým, těstoviny s mletým, \
    těstoviny s boloňskou omáčkou, quesadilla s kuřecím, tortilla s trhaným, taco s mletým, vejce \
    se slaninou, omeleta se šunkou";
const NO_MEAT: &str = "pórek, kari pasta, sezamová pasta, červená kari pasta, miso pasta, chilli pasta, rajčatová \
    pasta, olivový olej, hladká mouka, polohrubá mouka, strouhaný sýr, 1 lžíce olivového oleje, \
    cherry rajčátka, sušená rajčata, uzený sýr, uzené tofu, uzený tempeh, uzená paprika, uzená \
    sůl, mletý kmín, mletá paprika, sekaná petrželka, sekaná rajčata, drcená rajčata, bílé víno, \
    řapíkatý celer, sójová omáčka, teriyaki omáčka, sladká chilli omáčka, rýžové nudle, udon \
    nudle, vaječné nudle, kokosové mléko, arašídové máslo, bílý jogurt, řecký jogurt, zakysaná \
    smetana, smetana na vaření, smetana ke šlehání, kukuřice, červená čočka, cizrna v konzervě, \
    kidney fazole, bílé fazole, černé fazole, fazole v tomatě, bulgur, kuskus, quinoa, jáhly, \
    pohanka, polenta, halloumi, feta, mozzarella, parmazán, kozí sýr, balkánský sýr, hermelín, \
    plísňový sýr, tvrdý sýr, tavený sýr, tvaroh, vejce, bramborové knedlíky, houskový knedlík, \
    švestkové knedlíky, listové těsto, kynuté těsto, filo těsto, tortilly, pita chléb, naan, jarní \
    cibulka, červená cibule, čerstvý zázvor, citronová tráva, limetka, koriandr, bazalka, tymián, \
    rozmarýn, bobkový list, nové koření, kmín, kurkuma, římský kmín, garam masala, kari koření, \
    kapary, olivy, sušené švestky, rozinky, ořechy, vlašské ořechy, kešu, mandle, pistácie, sezam, \
    tahini, hummus, med, javorový sirup, hořčice, dijonská hořčice, majonéza, tatarka, tatarská \
    omáčka, kečup, kysané zelí, bílé zelí, červené zelí, kapusta, květák, brokolice, romanesco, \
    cuketa, lilek, dýně, hokkaidó, batáty, mrkev, petržel, celer, červená řepa, kedlubna, \
    ředkvičky, okurka, kyselé okurky, paprika, kapie, rajčata, baby špenát, mražený špenát, \
    mražený hrášek, rukola, polníček, ledový salát, žampiony, hříbky, sušené houby, hlíva \
    ústřičná, shiitake, zeleninový vývar, houbový vývar, zeleninový bujón, sójové maso, sójové \
    kostky, sójové nudličky, robi maso, seitan, veganská klobása, vegetariánské párky, rostlinný \
    burger, čočkové karbanátky, květákové řízky, celerový řízek, houbový guláš, fazolový guláš, \
    květákové placičky, cizrnová pomazánka, vajíčková pomazánka, burger z červené řepy, burger z \
    cizrny, burgerové bulky, koření na kuře, gyros koření, čočka, hrách, hrachová kaše, krupicová \
    kaše, rýžová kaše, těstoviny, špagety, penne, lasagne, gnocchi, noky, bramborové noky, \
    halušky, brynza, lívance, palačinky, povidla, jablka, hrušky, švestky, banán, borůvky, jahody, \
    maliny, čokoláda, kakao, vanilkový cukr, prášek do pečiva, droždí, kukuřičný škrob, solamyl, \
    rýžový ocet, jablečný ocet, balsamico, sriracha, sambal oelek, harissa, nori, wakame, tofu \
    natural, hedvábné tofu, máslo, ghí, margarín, mléko, voda, sůl, pepř, barevný pepř, \
    strouhanka, panko, krutony, chléb, toustový chléb, bageta, rohlíky, beraní rohy, pesto, \
    bazalkové pesto, granátové jablko, lasagne pláty, vlasové nudle, široké nudle, sklenička \
    bazalkového pesta, mražená zelenina, topinky, salsa, rostlinné mleté, den stará bageta, \
    vejce natvrdo, perlivá voda, rostlinný tuk";

#[test]
fn nothing_that_may_be_meat_passes_for_a_food_without_it() {
    let home = Home::new();
    for food in MAY_BE_MEAT.split(", ") {
        assert_ne!(home.has_in(food), HasMeat::No, "{food}");
    }
    for food in NO_MEAT.split(", ") {
        assert_eq!(home.has_in(food), HasMeat::No, "{food}");
    }
    // Among known ones, too.
    assert_eq!(home.has_in("rýže\n200 g hambalek"), HasMeat::Unknown);
    assert_eq!(home.has_in("rýže s hambalkem"), HasMeat::Unknown);
}

#[test]
fn something_else_to_take_instead_of_meat_leaves_the_meat() {
    let home = Home::new();
    for (meat, instead) in [
        ("200 g krevety", "tofu"),
        ("slanina", "tofu"),
        ("párky", "veganské"),
        ("karbanátky", "zeleninové"),
        ("losos", "robi"),
    ] {
        for food in [
            format!("{meat} (nebo {instead})"),
            format!("{meat} [nebo {instead}]"),
            format!("{meat} (případně {instead})"),
            format!("{meat}, nebo {instead}"),
            format!("{meat}/{instead}"),
            format!("{meat} / {instead}"),
            format!("{meat} - {instead}"),
            format!("{meat} – {instead}"),
            format!("{meat} nebo {instead}"),
        ] {
            assert_eq!(home.has_in(&food), HasMeat::Yes, "{food}");
        }
    }
    for food in ["krevety (tofu)", "krevety, tofu", "slanina, vege: tofu"] {
        assert_eq!(home.has_in(food), HasMeat::Yes, "{food}");
    }
    // What it is made of is no such choice.
    for food in [
        "vývar (zeleninový)",
        "burger (vegetariánský)",
        "párky, veganské",
        "karbanátky (zeleninové)",
        "tofu párky",
    ] {
        assert_eq!(home.has_in(food), HasMeat::No, "{food}");
    }
}

#[test]
fn a_food_that_does_not_say_of_what_is_not_sure() {
    let home = Home::new();
    for food in [
        "pizza",
        "mražená pizza",
        "hotová lasagne",
        "lasagne (mražená)",
        "mražené knedlíky",
        "knedlíky plněné",
        "plněné bramborové knedlíky",
        "knedlíky plněné, máslo",
        "500 g nudličky",
        "nudličky s rýží",
        "nudličky na másle",
        "želé bonbony",
        "ovocné želé",
        "gumoví medvídci",
    ] {
        assert_eq!(home.has_in(food), HasMeat::Unknown, "{food}");
    }
    for food in [
        "lasagne",
        "chlazené lasagne pláty",
        "těsto na pizzu",
        "bramborové knedlíky",
        "mražené houskové knedlíky",
        "knedlíky plněné švestkami",
        "papriky plněné rýží",
        "rýžové nudličky",
        "sójové nudličky",
        "kysané zelí",
    ] {
        assert_eq!(home.has_in(food), HasMeat::No, "{food}");
    }
}

#[test]
fn the_foods_to_blame_are_named() {
    let home = Home::new();
    let unsure = |ingredients: &str| {
        let id = home.knows(&format!("Večeře: {ingredients}"), ingredients);
        unsure_foods(&home.0.meal(id).expect("a meal"), &HashMap::new())
    };
    assert_eq!(
        unsure("200 g rýže\n500 g nudličky\n1 mražená pizza"),
        ["nudličky", "mražená pizza"]
    );
    assert!(unsure("200 g rýže\n1 cuketa").is_empty());
    // Nobody has to put that right: there is meat in it anyway.
    assert!(unsure("500 g nudličky\n100 g slanina").is_empty());
    assert!(unsure("").is_empty());
}

#[test]
fn an_exception_is_for_its_own_word_only() {
    let home = Home::new();
    for food in [
        "zeleninové kuřecí nudličky",
        "sójové kuřecí",
        "uzené s paprikou",
        "uzené a sýr",
        "uzené bez kosti",
        "sekaná s petrželkou",
        "zeleninový vývar s játrovými knedlíčky",
        "veganské párky a klobása",
        "karbanátky bez masa a šunka",
    ] {
        assert_eq!(home.has_in(food), HasMeat::Yes, "{food}");
    }
}

#[test]
fn the_name_of_a_dish_speaks_too() {
    let home = Home::new();
    let has = |name: &str| home.has(home.knows(name, "sůl"));
    for name in [
        "Nudle s kuřetem",
        "Hovězí na česneku",
        "Špagety po boloňsku",
        "Špagety carbonara",
        "Flíčky s uzeným",
        "Šunkofleky",
        "Vepřo knedlo zelo",
        "Moravský vrabec",
        "Svíčková",
        "Koprová omáčka s hovězím",
        "Zapečené brambory s uzeninou",
        "Segedín",
        "Guláš",
        "Pizza se šunkou",
        "Quiche lorraine",
        "Caesar salát",
        "Salát s tuňákem",
        "Pad thai s krevetami",
        "Sushi s lososem",
        "Burrito s masem",
        "Chilli con carne",
        "Lasagne s masovým ragú",
        "Musaka s mletým",
        "Plněné papriky s rýží a mletým",
        "Zelňačka s klobásou",
        "Kuřecí vývar s nudlemi",
        "Dršťková",
        "Smažený řízek s kaší",
        "Sekaná s kaší",
        "Sekaná",
        "Čevapi",
        "Pljeskavica",
        "Bryndzové halušky so slaninou",
        "Rybí filé na másle",
        "Losos s bramborem",
        "Hot dog",
        "Hot dogy",
        "Párky v těstíčku",
        "Gyros s tzatziki",
        "Tortilla s trhaným masem",
        "Fish and chips",
        "Kachna se zelím",
        "Žebírka na medu",
        "Křidélka na medu",
        "Kuřátko na paprice",
        "Kuře na paprice",
        "Steak s hranolkami",
        "Beef stroganoff",
        "Chicken tikka masala",
        "Kebab",
        "Lečo s klobásou",
        "Bramborový salát s řízkem",
        "Ptáčci s rýží",
        "Tresčí játra na chlebu",
        "Ančovičková pizza",
        "Zapékané těstoviny s uzeným masem",
        "Bramborová kaše s párkem",
        "Mořský vlk na másle",
        "Jazyk na smetaně",
        "Kosti pečené",
        "Krevetový koktejl",
        "Hrachová polévka s uzeným kolenem",
        "Koleno na pivu",
        "Prsa na bylinkách",
        "Stehna na česneku",
        "Játra na cibulce",
        "Kačer na zelí",
        "Selátko",
        "Beraní guláš",
    ] {
        assert_eq!(has(name), HasMeat::Yes, "{name}");
    }
    for name in [
        "Buchtičky se šodó",
        "Dýňový guláš",
        "Pizza margherita",
        "Chilli sin carne",
        "Lasagne se špenátem",
        "Musaka z lilku",
        "Bramboračka",
        "Kulajda",
        "Čočka s uzenou paprikou",
        "Rizoto s hříbky",
        "Rizoto (bez masa)",
        "Pórkový koláč",
        "Pasta s rajčaty",
        "Kari pasta s cizrnou",
        "Zeleninové špízy",
        "Smažený sýr",
        "Smažák v housce",
        "Květákový řízek",
        "Halušky s brynzou",
        "Kuskus se zeleninou",
        "Vajíčka natvrdo s koprovkou",
        "Tofu na paprice",
        "Sójové nudličky na smetaně",
        "Houbový stroganov",
        "Palak paneer",
        "Dhal",
        "Falafel v pitě",
        "Lečo s vejcem",
        "Knedlíky s vejci",
        "Uzený sýr na grilu",
        "Medové brambory",
        "Rakouská polévka",
        "Rakvičky se šlehačkou",
        "Kapustové karbanátky",
        "Krupicová kaše",
        "Vlkovy těstoviny",
        "Kostky tofu",
        "Kostičky dýně",
        "Slavkovský koláč",
        "Rybízový koláč",
        "Kolínka s mákem",
        "Selský oběd",
        "Beránek velikonoční",
    ] {
        assert_eq!(has(name), HasMeat::No, "{name}");
    }
}

#[test]
fn what_only_sounds_like_meat_is_none() {
    let home = Home::new();
    for food in [
        "1 l zeleninový vývar",
        "vývar (zeleninový)",
        "1 kostka zeleninového bujónu",
        "200 g uzené tofu",
        "200 g uzený sýr",
        "1 lžička uzená paprika",
        "hrst krutonů",
        "sekaná petržel",
        "sójové maso",
        "4 veganské párky",
        "100 g kapary",
        "mořská sůl",
        "máslo",
        "garam masala",
        "250 g hlíva ústřičná",
        "agar",
        "3 vejce",
        "husté kokosové mléko",
    ] {
        assert_eq!(home.has_in(food), HasMeat::No, "{food}");
    }
}

#[test]
fn a_word_that_may_be_meat_is_meat_until_it_says_otherwise() {
    let home = Home::new();
    let meat = [
        "6 plátků serrano",
        "4 burgery",
        "2 hamburgery",
        "burger v bulce",
        "burger, bulka",
        "burger z krkovičky",
        "směs na burger",
        "zeleninový nebo klasický burger",
        "4 špízy",
        "špíz",
        "1 perlička",
        "2 perličky",
        "300 ml demi glace",
        "demi-glace",
        "1 lžíce demiglace",
        "1 kolínko",
        "kolínko (uzené)",
        "2 uzená kolínka",
    ];
    for food in meat {
        assert_eq!(home.has_in(food), HasMeat::Yes, "{food}");
    }
    let none = [
        "4 burgerové bulky",
        "burgerová bulka",
        "hamburgerová bulka",
        "4 bulky na hamburgery",
        "4 bulky (na burgery)",
        "2 zeleninové burgery",
        "4 fazolové burgery",
        "burger z červené řepy",
        "burger z fazolí",
        "burger (vegetariánský)",
        "2 vege burgery",
        "4 zeleninové špízy",
        "perličková cibulka",
        "100 g tapiokové perličky",
        "500 g kolínka",
        "400 g těstoviny kolínka",
        "zapečená kolínka",
    ];
    for food in none {
        assert_eq!(home.has_in(food), HasMeat::No, "{food}");
    }
    // The same in the name of a meal, whatever is written under it.
    for (name, has) in [
        ("Burger s hranolkami", HasMeat::Yes),
        ("Burger z cizrny", HasMeat::No),
        ("Špízy na grilu", HasMeat::Yes),
        ("Perlička na víně", HasMeat::Yes),
        ("Pečené kolínko", HasMeat::Yes),
        ("Kolínka se sýrem", HasMeat::No),
        ("Těstoviny ze spíže", HasMeat::No),
    ] {
        assert_eq!(home.has(home.knows(name, "sůl")), has, "{name}");
    }
}

#[test]
fn nobody_knows_without_ingredients_and_a_person_has_the_last_word() {
    let home = Home::new();
    let dinner = home.knows("Večeře od babičky", "");
    assert_eq!(home.has(dinner), HasMeat::Unknown);
    let lentils = home.knows("Čočka bez masa", "");
    assert_eq!(home.has(lentils), HasMeat::No);
    // The name alone does not clear it.
    let sauce = home.knows("Svíčková omáčka bez masa", "1 l hovězí vývar\nsmetana");
    assert_eq!(home.has(sauce), HasMeat::Yes);
    let schnitzel = home.knows("Vepřový řízek", "strouhanka\n2 vejce");
    assert_eq!(home.has(schnitzel), HasMeat::Yes);

    let set = |id, said| home.0.set_meatless(id, said).expect("said");
    set(sauce, Some(true));
    assert_eq!(home.has(sauce), HasMeat::No);
    set(lentils, Some(false));
    assert_eq!(home.has(lentils), HasMeat::Yes);
    set(sauce, None);
    assert_eq!(home.has(sauce), HasMeat::Yes);
}

#[test]
fn meat_is_meat_wherever_the_household_keeps_it() {
    let home = Home::new();
    let id = home.knows("Večeře", "600 g kuřecí prsa");
    let frozen = HashMap::from([(key_of("kuřecí prsa"), "frozen".to_owned())]);
    let meal = home.0.meal(id).expect("a meal");
    assert_eq!(has_meat(&meal, &frozen), HasMeat::Yes);
}

#[test]
fn only_meals_without_meat_are_offered_for_the_evening() {
    let home = Home::new();
    for number in 0..6 {
        home.knows(&format!("Kuře {number}"), "1 kuře");
    }
    home.knows("Cosi", "");
    let pancakes = home.knows("Palačinky", "3 vejce");
    let dumplings = home.knows("Knedlíky", "švestky");
    let good = HashSet::from([pancakes, dumplings]);
    let offered = |offset: i32| -> HashSet<i64> {
        let suggested = chances().map(|chance| {
            let found = suggest(&home.0, &home.ask(offset), TODAY, || chance).expect("asked");
            found.expect("a meal").meal.id
        });
        suggested.collect()
    };
    assert!(offered(0).len() > 2);
    assert!(home.say(0, true, "a").is_empty());
    assert_eq!(offered(0), good);
    // For that evening alone.
    assert!(offered(1).len() > 2);

    let three = three::offers(&home.0, &home.ask(0), TODAY, || 0.5).expect("offered");
    let three: HashSet<i64> = three.iter().map(|offer| offer.meal.id).collect();
    assert_eq!(three, good);
    // Rather none than one with meat.
    let mut others = home.ask(0);
    others.exclude = good;
    assert!(
        suggest(&home.0, &others, TODAY, || 0.5)
            .expect("asked")
            .is_none()
    );

    assert!(home.say(0, false, "b").is_empty());
    assert!(offered(0).len() > 2);
}

#[test]
fn a_week_and_a_walk_keep_the_evening_without_meat() {
    let home = Home::new();
    for number in 0..8 {
        home.knows(&format!("Kuře {number}"), "1 kuře");
    }
    let pancakes = home.knows("Palačinky", "3 vejce");
    home.say(2, true, "a");
    let request = |replan, revision| FillRequest {
        days: (0..5)
            .map(|offset| FillDay {
                date: TODAY + offset.days(),
                who: Who::Two,
                revision,
            })
            .collect(),
        workday_minutes: None,
        prefer_at_home: false,
        replan,
        new_dishes: false,
    };
    let monday = crate::dates::monday_of(TODAY);
    for (round, chance) in chances().step_by(7).enumerate() {
        let revision = i64::try_from(round).expect("small");
        fill(&home.0, monday, &request(true, revision), TODAY, || chance).expect("planned");
        assert_eq!(home.meal_on(2), Some(pancakes));
        assert_eq!(home.day(2).clash, None);
    }

    let question = |refused: &[i64]| walk::Question {
        date: TODAY + 2.days(),
        days: vec![WalkDay {
            date: TODAY + 2.days(),
            who: Who::Two,
            meal_id: None,
        }],
        refused: refused.iter().copied().collect(),
        workday_minutes: None,
        prefer_at_home: false,
        new_dishes: false,
    };
    for chance in chances() {
        let answer = walk::offer(&home.0, &question(&[]), TODAY, || chance).expect("offered");
        assert_eq!(answer.suggestion.expect("a meal").meal.id, pancakes);
    }
    let answer = walk::offer(&home.0, &question(&[pancakes]), TODAY, || 0.5).expect("offered");
    assert!(answer.suggestion.is_none());
    assert_eq!(answer.refused_fit, 1);
}

#[test]
fn a_planned_dinner_stays_and_what_was_said_stays_with_the_evening() {
    let home = Home::new();
    let chicken = home.knows("Kuře", "1 kuře");
    let stew = home.knows("Cosi", "");
    let pancakes = home.knows("Palačinky", "3 vejce");
    home.plan(0, chicken);
    home.plan(1, pancakes);
    let before = home.shown(0);
    home.say(0, true, "a");
    // Sent again it changes nothing.
    home.say(0, true, "a");
    assert_eq!((home.shown(0), home.meal_on(0)), (before, Some(chicken)));
    let day = home.day(0);
    assert_eq!((day.is_meatless, day.clash), (true, Some(HasMeat::Yes)));

    let swap = Move {
        from: home.shown(0),
        to: home.shown(1),
        nobody_cooks: false,
    };
    let (_, done) =
        change(&home.0, TODAY, |store| move_dinner(store, &swap, TODAY)).expect("moved");
    let day = home.day(0);
    assert_eq!((day.is_meatless, day.clash), (true, None));
    let day = home.day(1);
    assert_eq!((day.is_meatless, day.clash), (false, None));
    put_back(&home.0, &done.undo, TODAY).expect("taken back");
    assert_eq!(home.day(0).clash, Some(HasMeat::Yes));

    // Whoever wants it all the same may have it, also one that says nothing.
    let picked = DayChange {
        who: Who::Two,
        meal_id: Some(stew),
        revision: home.shown(0).revision,
        portions: None,
    };
    let day = change_day(&home.0, TODAY, &picked, TODAY).expect("planned");
    assert_eq!(day.clash, Some(HasMeat::Unknown));

    home.say(0, false, "b");
    let day = home.day(0);
    assert_eq!((day.is_meatless, day.clash), (false, None));
    assert_eq!(home.say(-1, true, "c").len(), 1, "the day is over");
}

#[test]
fn a_dinner_for_two_evenings_tells_of_the_second_one_as_well() {
    let home = Home::new();
    let chicken = home.knows("Kuře", "1 kuře");
    home.plan(0, chicken);
    home.say(1, true, "a");
    assert_eq!(home.day(0).again_clash, None);
    let wish = crate::twice::Wish {
        cooked: home.shown(0),
        again: home.shown(1),
        other_to: None,
    };
    change(&home.0, TODAY, |store| {
        crate::twice::cook_twice(store, &wish, TODAY)
    })
    .expect("planned");
    let day = home.day(0);
    assert_eq!((day.clash, day.again_clash), (None, Some(HasMeat::Yes)));
    assert_eq!(home.day(1).clash, Some(HasMeat::Yes));
    home.say(1, false, "b");
    assert_eq!(home.day(0).again_clash, None);
}

#[test]
fn no_dinner_with_meat_is_swapped_there() {
    let home = Home::new();
    let chicken = home.knows("Kuře", "1 kuře");
    let pancakes = home.knows("Palačinky", "3 vejce");
    let pasta = home.knows("Těstoviny", "špagety");
    home.plan(0, pasta);
    home.plan(1, chicken);
    home.plan(2, pancakes);
    let swapped = || -> HashSet<i64> {
        let swaps = swaps(&home.0, TODAY).expect("swaps").into_iter();
        swaps
            .map(|swap| swap.day.meal.expect("a dinner").id)
            .collect()
    };
    assert_eq!(swapped(), HashSet::from([chicken, pancakes]));
    home.say(0, true, "a");
    assert_eq!(swapped(), HashSet::from([pancakes]));
    // Nor away from today.
    home.say(0, false, "b");
    home.say(2, true, "c");
    home.plan(0, chicken);
    home.plan(1, pasta);
    assert_eq!(swapped(), HashSet::from([pasta]));
}

#[test]
fn something_quick_has_no_meat_either() {
    let home = Home::new();
    let slow = home.knows_for("Lasagne", "špenát", 120);
    let ham = home.knows_for("Šunka", "sůl\nšunka", 5);
    let bread = home.knows_for("Chléb s máslem", "chléb", 10);
    crate::stock::say(&home.0, ["chléb", "šunka"].into_iter(), TODAY).expect("at home");
    home.plan(0, slow);
    let quick = |chance: f64| {
        let wish = Hurry {
            shown: home.shown(0),
            instead: None,
        };
        let look = |store: &_| find_quick(store, &wish, TODAY, || chance);
        match home.0.as_if(look).expect("looked") {
            Found::Ready(Instead::Meal(id)) => id,
            _ => panic!("nothing quick"),
        }
    };
    assert!(chances().any(|chance| quick(chance) == ham));
    home.say(0, true, "a");
    assert!(chances().all(|chance| quick(chance) == bread));
}

#[test]
fn a_dinner_with_meat_makes_way_to_an_evening_that_may_have_it() {
    let home = Home::new();
    let chicken = home.knows("Kuře", "1 kuře");
    home.plan(0, chicken);
    home.say(1, true, "a");
    let away = |home: &Home| {
        let look = |store: &Store| {
            make_way(store, TODAY)?;
            let plan = store.plan()?;
            Ok(plan
                .iter()
                .find(|day| day.meal_id.is_some())
                .map(|day| day.date))
        };
        home.0.as_if(look).expect("looked")
    };
    assert_eq!(away(&home), Some(TODAY + 2.days()));
    // Better there than nowhere.
    for (offset, mark) in [(2, "b"), (3, "c"), (4, "d")] {
        home.say(offset, true, mark);
    }
    assert_eq!(away(&home), Some(TODAY + 1.day()));
}

#[test]
fn the_three_of_both_phones_end_when_it_is_said() {
    let home = Home::new();
    for number in 0..4 {
        home.knows(&format!("Kuře {number}"), "1 kuře");
        home.knows(&format!("Knedlíky {number}"), "švestky");
    }
    let open = |instead_of: Option<i64>| {
        let ask = three::Open {
            wish: home.ask(0),
            instead_of,
            meals: None,
            is_sent: false,
        };
        three::open(&home.0, &ask, TODAY, || 0.1).expect("opened")
    };
    let first = open(None).three.expect("some").mark.number;
    let is_there = || three::shared(&home.0, TODAY).expect("read").is_some();
    assert!(is_there());
    home.say(0, true, "a");
    assert!(!is_there());
    // The phone that still shows them gets others, not the same.
    let others = open(Some(first)).three.expect("some");
    assert_ne!(others.mark.number, first);
    assert!(
        others
            .offers
            .iter()
            .all(|offer| offer.meal.name.starts_with("Knedlíky"))
    );
    home.say(0, false, "b");
    assert!(!is_there());
}
