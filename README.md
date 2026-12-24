# menu

*What's for dinner? A small self-hosted app for one household: it picks tonight's
dinner or a whole week from your own list of meals, makes the shopping list and
shows recipes. One Rust binary with SQLite, one shared password, a mobile web UI
in Czech. MIT licensed.*

Co k večeři? Malá aplikace pro jednu domácnost, která běží na vlastním serveru.

- Vybere večeři na dnešek, nebo s vámi den po dni projde celý týden: „Beru“, nebo „Nemáme chuť“.
- Umí počítat s tím, kdo jí (dva nebo rodina), s časem na vaření, s tím, co je doma,
  a s tím, co je potřeba spotřebovat.
- Pamatuje si, co chcete častěji a co už ne.
- Sestaví nákupní seznam a ukáže recept přepočtený na počet porcí.
- Při vaření ukazuje jeden krok za druhým velkým písmem a displej nechá svítit.
- Do nákupu jde připsat cokoli dalšího a seznam je seřazený podle oddělení v obchodě.
- Nákup a Doma se na všech telefonech samy obnovují, takže nakupovat můžou dva najednou.
- Nákupní seznam funguje i v obchodě bez signálu.
- Ke každému jídlu může mít fotku. Zmenší ji už telefon a údaje o místě z ní odstraní.
- Ovládá se z mobilu; přihlašuje se jedním společným heslem.

## Spuštění

Image je `ghcr.io/kadledav/menu` pro linux/amd64 a linux/arm64. Použijte tag
i digest z poznámek k vydání; tag `latest` neexistuje.

1. Zkopírujte [deploy/docker-compose.example.yml](deploy/docker-compose.example.yml).
2. Doplňte image a `MENU_PUBLIC_HOST`.
3. Vytvořte adresář pro data a předejte ho uživateli kontejneru:
   `sudo mkdir -p /srv/menu && sudo chown 65532:65532 /srv/menu`
4. Vedle compose souboru vytvořte soubor `.env` s řádkem `MENU_PASSWORD='vaše heslo'`.
   Apostrofy jsou důležité: bez nich se `$` v hesle rozvine a heslo se tiše zkrátí.
5. Spusťte `docker compose up -d`.

Po prvním vydání je balíček na ghcr.io soukromý. Jednou ho zveřejněte v Package
settings → Change visibility → Public (nejde to vrátit zpět).

Aplikace mluví jen HTTP na portu 8080, takže před ni patří reverzní proxy s TLS.
Kontejner běží bez roota (výchozí `65532:65532`), se souborovým systémem jen pro
čtení a bez capabilities. Zapisuje jen do `/data`. Stačí mu asi 4 MB paměti,
při nahrávání fotek z více telefonů najednou kolem 8 MB.

## Nastavení

Vše se nastavuje proměnnými prostředí.

| Proměnná | Výchozí | Význam |
|---|---|---|
| `MENU_PASSWORD` | (povinná) | Společné heslo, aspoň 8 znaků. Po změně se všechna zařízení odhlásí. |
| `MENU_PUBLIC_HOST` | (prázdné) | Jméno, pod kterým je aplikace dostupná, např. `menu.example.com`. Jiné jméno odmítne a cookie posílá jen přes HTTPS. |
| `MENU_TIMEZONE` | `Europe/Prague` | Časové pásmo, podle kterého se určuje dnešek. |
| `MENU_LISTEN` | `0.0.0.0:8080` | Adresa a port serveru. |
| `MENU_DB` | `/data/menu.sqlite` | Soubor s databází. |

## Data a záloha

Všechno je v databázi SQLite v `/data`, ve výchozím nastavení tedy v adresáři
`/srv/menu` na hostiteli. Vedle databáze mohou být soubory `-wal` a `-shm`, patří
k ní, proto zálohujte vždy celý adresář.

Záloha (v adresáři s compose souborem):

```sh
docker compose stop
sudo cp -a /srv/menu /srv/menu-zaloha-$(date +%F-%H%M)
docker compose start
```

Obnova (místo `DATUM` doplňte jméno zálohy; současná data zůstanou v `/srv/menu-pred-obnovou`):

```sh
docker compose stop
sudo mv /srv/menu /srv/menu-pred-obnovou
sudo cp -a /srv/menu-zaloha-DATUM /srv/menu
docker compose start
```

`cp -a` zachová vlastníka i práva. Snapshot souborového systému (ZFS, btrfs) jde
udělat i za běhu.

## Aktualizace

Zálohujte data, v compose souboru změňte tag i digest a spusťte
`docker compose up -d`. Starší verze neotevře databázi, kterou už převedla novější.
Verze 0.2.0 databázi z 0.1 převede při prvním spuštění, zpátky na 0.1 se dá vrátit
jen ze zálohy. Zámky dnů v jídelníčku zmizí, plánování naplánované dny samo nemění.
Verze 0.3.0 databázi převede znovu, z 0.1 i z 0.2. Množství v receptech a nákupu
zůstanou stejná.
Verze 0.4.0, 0.5.0 a 0.6.0 ji převedou z kterékoli starší, co je zaškrtnuté v nákupu, zůstane.

Aplikace je uložená v telefonu, proto se po aktualizaci serveru na chvíli ukáže stará
verze a pak se sama načte nová. Co má někdo zrovna rozepsané, nechá dopsat.

## Dnešek a vaření

Dnes ukáže naplánovanou večeři a co na ni ještě chybí koupit. Když žádná není, rovnou jednu
nabídne pro ty, kdo ten den obvykle jedí. Podle čeho se vybírá, je nahoře a klepnutím se
to změní. Klepnutím na „pro rodinu · 3 porce“ se změní, kdo jí a kolik se vaří.

- „Vařit“ otevře recept po krocích. Dlouhý odstavec se rozdělí mezi větami. Rozdělané vaření zůstane
  v telefonu na stejném kroku, i když se zamkne nebo stránka načte znovu, a jde to dál i bez
  spojení. Když se ta večeře mezitím zruší nebo vymění, aplikace se k ní po otevření sama nevrací.
  „Suroviny“ ukážou množství pro ten večer.
- Displej nezhasne, pokud to telefon webovým stránkám dovolí (v aplikaci na ploše iPhonu až
  od iOS 18.4).
- U kroku s časem („vařte 20 minut“, „2 a půl hodiny“, „tři čtvrtě hodiny“) jde spustit odpočet,
  i několik najednou. Ukáže, v kolik skončí, a na konci krátce pípne. Běží dál, i když vaření
  zavřete křížkem: Dnes ukazuje, kolik zbývá, a klepnutím se k vaření vrátíte. Pípne na kterékoli
  stránce aplikace, ale jen dokud je otevřená a displej svítí: na zamčeném iPhonu to webová stránka
  neumí a ztišený telefon zůstane potichu. U rozmezí platí kratší čas, a kde čas není jasný,
  odpočet se nenabídne. Když ještě nějaký běží, „Hotovo“ se zeptá, jestli vaření opravdu ukončit.
- Když druhý telefon večeři změní nebo nakoupí, Dnes se po návratu do aplikace překreslí.
- Bez spojení ukáže Dnes večeři, jak ji telefon viděl naposledy, i s receptem, a pokračovat jde
  i v rozdělaném vaření.
- Když je na dnešek večeře naplánovaná a vyberete „Něco jiného“ a „Dáme si to“, zeptá se, jestli tu
  původní přesunout, nebo vyřadit. „Vrátit“ dá všechno zpátky.
- Den po večeři se Dnes zeptá, jaké to bylo: „Dáme si častěji“, „Občas“, „Už ne“. Odpovídat
  nemusíte, další den otázka zmizí. „Už ne“ jídlo přestane nabízet, mezi recepty ale zůstane
  a naplánovat se dá. Změnit se to dá na receptu v řádku „Jak často?“.
- Když se večeře zruší a maso nebo jiné rychle se kazící jídlo už je koupené, Dnes se jednou
  zeptá, co s ním: na každé maso a rybu zvlášť, na všechno ostatní najednou. Zeptá se i tehdy,
  když se ho uvaří míň a zbude aspoň na porci. Na jídlo, se kterým počítá jiná naplánovaná
  večeře, se neptá.
  - „Brzy uvaříme“: jídla s ním se nabízejí přednostně, ve všední dny ale ne ta nad hodinu.
  - „Dali jsme do mrazáku“: zůstane v Doma půl roku a už se na něj nikdo neptá.
  - „Už nemáme“: zmizí z Doma i z košíku a nákup ho zase napíše. Platí to pro všechno, co toho
    bylo, i když je na to mezitím naplánovaná večeře. Co jste mezitím koupili znovu, zůstane
    a telefon to řekne.
- V Jídlech se hledá podle názvu i surovin, bez háčků a v jakémkoli tvaru: „kure“ najde
  i kuřecí, „brambora“ i brambory. „Ryba“ najde i lososa nebo tresku, „houby“ i žampiony
  a „polévka“ i kulajdu nebo vývar. „Maso“ najde maso i uzeniny, ale ne ryby, „bez masa“
  jídla bez masa i bez ryb. Víc slov hledání zúží. Po návratu z receptu je hledání i místo
  v seznamu, kde byly.
- „Naplánovat“ na receptu ho dá na vybraný den. Když tam už něco je, zeptá se, jestli to
  přesunout, nebo vyřadit. Kdo ten večer jí a kolik porcí se vaří, u dne zůstane, a co je
  koupené, se počítá jako při přesunutí.

## Plánování týdne

Tlačítko „Naplánovat týden“ se zeptá, které dny a kdo jí, a pak nabízí jedno jídlo
po druhém. Do jídelníčku se nic nezapíše, dokud na konci neklepnete na „Uložit
týden“. „Naplánovat rovnou“ vybere celý týden naráz a hned ho zapíše. Rozdělané plánování
si pamatuje telefon do konce dalšího dne, přežije tedy i zavření stránky nebo výpadek spojení.

- Co jste měli, vrátí se obvykle až asi za šest týdnů, když je z čeho vybírat (aspoň
  60 jídel, která se na daný den hodí). S menším výběrem se čekání plynule zkracuje:
  se 30 jídly na tři týdny, s deseti na jeden.
- Na co nebyla chuť, to se při velkém výběru asi tři týdny skoro nenabízí a po sedmi
  týdnech je to zapomenuté. „Něco jiného“ na stránce Dnes platí polovičně. Jídlo nad hodinu
  odmítnuté ve všední den se na víkend nabízí dál.
- Stejné maso se v pěti dnech objeví nejvýš dvakrát a stejná příloha ne dva dny po
  sobě, pokud je jiná možnost. Aplikace to ví jen o jídlech z importu s `--categories`.
- Jídla ze stejné skupiny (v úpravě jídla „Podobná jídla“) se nenabízejí dřív než po
  dvou týdnech, pokud je z čeho vybírat.
- Co si chcete dát častěji, se po odpočinku nabízí přednostně, a na co se dlouho nedostalo, to
  taky. Jídla nad hodinu se ve všední dny nabízejí jen občas; úplně je vynechá „Do hodiny“
  v části „Čas a co je doma“.
- Dny, jedlíky i čas na vaření si aplikace pamatuje na příště. Dokud neví, kdo ten den jí,
  počítá s celou rodinou, a v domácnosti bez dětí se dvěma.
- Tipy na nová jídla se nabídnou jen s volbou „Přidat i něco nového“, nejvýš dva při
  jednom plánování. Uložením týdne nebo tlačítkem „Přidat mezi naše“ se z tipu stane vaše jídlo.
- Když stejný týden mezitím naplánuje někdo na druhém telefonu, nic se nepřepíše:
  u každého takového dne vyberete, co platí.
- Kolik je v domácnosti dospělých a dětí a kolik sní dítě, se zadává v nastavení.
  Když přijdou hosté nebo někdo chybí, změní se počet porcí jen pro ten večer: na stránce Dnes
  klepnutím na počet porcí, v Týdnu tužkou u dne, řádek „Vařit“. Nákup i recept se podle něj
  přepočítají.

### Když se plány změní

„Přesunout“ na stránce Dnes, nebo v Týdnu tužka u dne a „Přesunout na jiný den“, nabídne
nejbližší dny. Na volný den se večeře přesune, s obsazeným se prohodí. „Dnes nevaříme“
ji dá na nejbližší volný den a dnešek nechá bez vaření. Kdo ten večer jí a kolik porcí se
vaří, zůstane u dne; volný den to převezme od večeře. Co je koupené, zůstane koupené,
i když se večeře přesune do jiného týdne: v tom případě přejde do Doma. Jen maso a ryby na večeři
o víc než tři dny později nestačí, nákup je napíše znovu a Dnes se zeptá, co s těmi koupenými. Co na ni ještě
chybí, je v seznamu toho týdne, kam patří. Když jídelníček mezitím změnil druhý telefon,
nic se nepřesune a ukáže se, co platí.

## Nákup

- Do pole „Přidat“ napište cokoli, klidně víc věcí s čárkou mezi nimi: `mléko 2 l,
  papírové utěrky`. Vidí to oba telefony a zůstane to v seznamu, dokud se to nekoupí
  a neuklidí, ať je otevřený kterýkoli týden. Co jste přidali dřív, to se při psaní nabízí.
  Čárka v závorce věci neodděluje: `jogurt (bílý, řecký)`.
- Nákup se otevře na nejbližším týdnu, na který je ještě co koupit. Kdo v Týdnu klepne na
  „Nákupní seznam“, tomu se do půlnoci otevírá ten. Druhému telefonu taky, ale na pozdější
  týden přejde, až když na večeře tohoto týdne nic nechybí. Dokud chybí, je na obou
  telefonech nad seznamem odkaz na ten druhý.
- Když stejnou surovinu potřebuje i večeře, je v seznamu jednou. Množství se sečtou
  a zaokrouhlí nahoru na to, co se dá koupit (`2 l` a `150 ml` je `2,5 l`). Kolik je na večeře
  a co se přidalo, ukáže „…“.
- „Jen na dnešek“ nad seznamem nechá jen to, co je potřeba na dnešní večeři, a věci, které
  jste přidali sami: ty žádný den nemají a čekají na nejbližší nákup. Kolik je toho na jindy,
  je napsané hned pod tím. Druhý den je zase vidět všechno.
- Když se na večeři začne vařit víc (víc porcí, jiní jedlíci, upravený recept), rozdíl
  přibude v seznamu, i když už je nákup v košíku nebo v Doma. Když míň, nic se nemění.
- Co už doma je, se nemusí zaškrtávat jako koupené. Pod „…“ je „Tentokrát máme“, které platí
  jen na večeře z tohoto seznamu, ať se pak vaří jakkoli moc a třeba i v jiném týdnu,
  a do Doma nic nezapíše. Když se na ten den naplánuje jiné jídlo, platit přestane.
  Vedle něj je „Máme vždycky“, po kterém se surovina přestane kupovat. Obojí jde hned
  vrátit. „Tentokrát máme“ jde zrušit i později, dole v „Doma už je“ tlačítkem „Přece koupit“.
- Řádky jsou podle oddělení v pořadí běžného supermarketu, mražené až na konci. Tlačítkem
  „…“ se ukáže, na které večeře věc je, a jde tam změnit oddělení. Aplikace si ho pamatuje.
- Zaškrtnuté zmizí z oddělení a čeká dole v řádku „V košíku“. Klepnutím se rozbalí
  a zaškrtnutí jde zrušit. Omyl hned po klepnutí vrátí tlačítko „Vrátit“.
- „Uklidit nákup domů“ zapíše do Doma to, co je potřeba na večeře. Co jste přidali
  sami, jen zmizí ze seznamu, i když je to jídlo: aplikace neví, kdy ho sníte, a na další
  večeře by ho pak neprávem nenapsala.

### Bez signálu

Seznam, který telefon naposledy viděl, se otevře i bez spojení se serverem, také po
novém spuštění z plochy. Zaškrtávat, přidávat, upravovat i měnit oddělení jde dál;
změny počkají v telefonu a odešlou se, jakmile je spojení, každá právě jednou.
Telefon si nechává i seznam na příští týden, pokud ho už viděl: v pondělí se bez spojení
otevře ten nový, i když v minulém něco zbylo.

Když jeden seznam mění dva telefony, co někdo koupil, je koupené a zaškrtnutí zruší jen
ten, kdo ho viděl. Když totéž koupili oba, zůstane to v košíku, dokud to nevrátí oba.
Co přibylo mezitím, zůstane v seznamu jako zbytek. Kdo zruší zaškrtnutí něčeho, co druhý
telefon mezitím uklidil do Doma, dostane o tom zprávu; v Doma to zůstane. Text přidané
věci a oddělení platí podle toho, čí změna dorazila na server poslední.

Bez spojení nejde uklidit nákup do Doma, otevřít týden, který v telefonu ještě nebyl,
odhlásit se a používat ostatní stránky (Týden, Doma, Jídla, Nastavení). Řeknou to. Dnes ukáže
jen naposledy známou večeři. Rozdělané vaření jde dál.

- Otevřít aplikaci bez spojení jde jen přes HTTPS, jinak to prohlížeče nedovolí.
- Na iPhonu si ji přidejte na plochu. Stránkám v Safari systém po týdnu bez použití
  uložená data maže. Ikona na ploše má vlastní přihlášení i vlastní uložený seznam.
- Po odhlášení v telefonu ze seznamu nic nezůstane. Dokud něco čeká na odeslání,
  odhlásit se nejde.

## Co je doma

- Aplikace si pamatuje, kolik se na večeře koupilo, a sama to z nich odečítá; vy žádná
  množství nezadáváte. Co se koupilo bez množství, vystačí na tolik večeří, na kolik se
  kupovalo.
  Jednotky, které se nedají porovnat, se nezastupují: `500 g` mrkve doma není `3 mrkve`,
  takže je nákup chce a jedním klepnutím řeknete „Tentokrát máme“.
  Kvůli lžíci nebo surovině bez množství se nekupuje, dokud jí je aspoň 10 g, 10 ml nebo
  kus, a nic se za ni neodečte.
  Co jste do Doma přesunuli ještě před verzí 0.5.0, se dál počítá na večeře, ne na množství.
  Verze 0.1 přesunuté jídlo od ručně zapsaného nerozlišovala, takže po přechodu z ní je doma
  napořád: hned po aktualizaci projděte Doma a odeberte, co už není.
- Když se večeře prohodí nebo zruší, co se nesnědlo, počká na další večeři, nejdéle 14 dní
  po té původní nebo po přesunutí do Doma. Maso a ryby jen tři dny po té původní, pokud nejsou
  v mrazáku nebo označené ke spotřebování. Potom jsou v „Asi už došlo“ a nákup je napíše znovu.
  Když se k nim včas nebo k mraženým přikoupí další, počítá se všechno jako čerstvé.
- Co se snědlo, zmizí. Jen trvanlivé, koření a nápoje se přesunou do sbalené části „Asi už
  došlo“ a zmizí po 14 dnech. „Ještě je“ platí na jednu další večeři, ať je na ni potřeba kolik chce,
  nejdéle 14 dní, „Máme vždycky“, dokud to neodeberete.
- Co napíšete ručně, zůstane, dokud to neodeberete, a počítá se, že toho je dost.
- Na sůl, olej, mouku, ocet, koření a podobné se Nákup jednou zeptá. Co máte doma vždycky,
  přejde do Doma natrvalo. Později to jde doplnit i odebrat dole na stránce Doma.
- Klepnutím označíte, co je potřeba spotřebovat. V seznamu je to pak první a jídla, kde se to
  využije, se nabízejí přednostně.
- Různé tvary slova jsou jedna surovina (`mrkev`, `2 mrkve`). V Nákupu a v Doma jsou běžné suroviny
  v základním tvaru: z `300 g mletého masa` je „mleté maso“. V receptu zůstane, co jste
  napsali. Místo obecné suroviny stačí doma její běžný druh (červená cibule místo cibule,
  hladká mouka místo mouky). Kde si aplikace není jistá, surovinu radši napíše do nákupu.
- Obyčejná voda se nekupuje a mezi chybějící suroviny se nepočítá.

Nákupní seznam zaokrouhluje nahoru na to, co se dá koupit: kusy na celé, gramy
a mililitry na desítky. Lžíce a špetky v něm množství nemají, vedle jiného množství
je z nich „trochu“. Recept přepočtený na jiný počet porcí zaokrouhluje na to, co se
dá odměřit (`38 g` na `40 g`, `¾ cibule` na celou). Uložený recept se nemění.

Známé omezení: co se snědlo, se počítá z jídelníčku a receptů. Když recept upravíte
až po večeři, změní se tím i to, co se podle aplikace snědlo.

## Zápis ingrediencí

Jedna ingredience na řádek, množství na začátku nebo na konci:

```
500 g mleté hovězí
cibule 2 ks, nadrobno
1 1/2 hrnku rýže
2 stroužky česneku
smetana (12%)
sůl
```

- Jednotky: `g`, `dkg`/`deka`, `kg`, `ml`, `cl`, `dl`, `l`, `ks`, lžíce (`PL`), lžička (`ČL`),
  hrnek, stroužek, plechovka, konzerva, balení, svazek, plátek, kostka, špetka.
- Čísla: `2`, `1,5`, `1/2`, `½`, `¼`, `¾`. Číslo bez jednotky znamená kusy, `špetka soli` je jedna.
- Poznámka je to, co následuje za první čárkou nebo závorkou.
- Řádek bez srozumitelného množství (např. `2-3 cibule`) zůstane, jak je napsán.

## Hromadný import jídel

`tools/import.py` nahraje do běžící aplikace jídla i s fotkami z adresáře, ve
kterém je `recipes.json`, `photos/` a `thumbs/` (náhledy). Stačí mu Python 3 bez
dalších knihoven, formát souborů popisuje `--help`.

```sh
python3 tools/import.py ADRESAR https://menu.example.com
```

Na heslo se zeptá, nebo ho vezme z proměnné `MENU_PASSWORD`. Spouštět se dá
opakovaně: jídlo se stejným klíčem (`slug`) nebo názvem přeskočí a jen mu doplní
chybějící fotku. S `--update` přepíše i recept a fotku tím, co je v souborech;
jídla, která někdo upravil v aplikaci, nechá být.
Jídlo, které jste v aplikaci odebrali, přidá znovu.

`--tips SOUBOR` přidá tipy na nová jídla ve stejném formátu jako `recipes.json`.
`--categories SOUBOR` doplní, která jídla jsou si podobná a jakou mají přílohu
a maso, aby se sousední večeře lišily. Co z jeho záznamu o jídle zmizí, to
`--update` odebere i v aplikaci. Skupinu zrušenou v aplikaci import nevrátí.

Fotky ze souborů posílá tak, jak jsou, údaje o místě z nich odstraňte předem.
Fotka má mít nejvýš 600 kB, náhled 40 kB.

## Vývoj

Potřebujete Rust (verzi určuje `rust-toolchain.toml`).

```sh
mkdir -p dev-data
MENU_DB=dev-data/menu.sqlite MENU_PASSWORD=lokalni-vyvoj MENU_LISTEN=127.0.0.1:8080 cargo run
```

Frontend v `web/` je součástí binárky, po jeho změně je potřeba nový build.

Stránka uložená v telefonu může být starší než server. Když změna API znamená, že by
se stará stránka se serverem nedomluvila, zvedněte `API_VERSION` v `src/http.rs`
i v `web/js/api.js`. Server pak starou stránku odmítne a ta se načte znovu. Každá
odpověď nese hlavičku `Menu-Version`, proxy před aplikací ji musí propustit.

Kontroly, které běží i v CI:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
node --test 'tests/web/*.test.mjs'
python3 tools/dep-age.py            # nic mladšího než 5 dní
python3 tools/licenses.py --check   # bez --check soubor přegeneruje
docker build -t menu .              # s Podmanem přidejte --format docker
python3 tools/image-smoke.py menu
```

Vydání: zvedněte `version` v `Cargo.toml`, spusťte `cargo check` (zapíše novou
verzi do `Cargo.lock`), commitněte oba soubory, a až CI na `main` projde,
otagujte commit `vX.Y.Z`. Workflow otestuje obě platformy a
zveřejní `ghcr.io/kadledav/menu:X.Y.Z`; už vydaný tag nepřepíše.

## Licence

[MIT](LICENSE). Licence knihoven jsou v [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)
a v image v `/licenses`.
