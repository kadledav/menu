# menu

*What's for dinner? A small self-hosted app for one household: it picks tonight's
dinner or a whole week from your own list of meals, makes the shopping list and
shows recipes. One Rust binary with SQLite, one shared password, a mobile web UI
in Czech. MIT licensed.*

Co k večeři? Malá aplikace pro jednu domácnost, která běží na vlastním serveru.

- Na dnešek nabídne tři různé večeře s fotkami najednou, nebo s vámi den po dni projde celý týden:
  „Beru“, nebo „Nemáme chuť“.
- Když je na naplánovanou večeři pozdě, najde něco rychlého z toho, co je doma, a tu původní přesune.
- Umí počítat s tím, kdo jí (dva nebo rodina), s časem na vaření, s tím, co je doma,
  a s tím, co je potřeba spotřebovat.
- Pamatuje si, co chcete častěji a co už ne.
- Recept zkopírovaný z webu rozdělí na název, porce, suroviny a postup.
- Sestaví nákupní seznam a ukáže recept přepočtený na počet porcí.
- Při vaření ukazuje jeden krok za druhým velkým písmem a displej nechá svítit.
- Do nákupu jde připsat cokoli dalšího a seznam je seřazený podle oddělení v obchodě.
- Nákup a Doma se na všech telefonech samy obnovují, takže nakupovat můžou dva najednou.
- Nákupní seznam funguje i v obchodě bez signálu.
- Ke každému jídlu může mít fotku. Zmenší ji už telefon a údaje o místě z ní odstraní.
  Když leží na boku, otočíte ji v úpravě jídla tlačítkem „Otočit“.
- Ovládá se z mobilu; přihlašuje se jedním společným heslem.
- Nápověda „Jak to funguje“ je v Nastavení, i s krátkým videem bez zvuku.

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

## Hádání hesla

Kdo zkouší uhodnout heslo z několika adres, ostatním přihlášení nezavře: špatná hesla se počítají každému
zařízení zvlášť.

- Pět špatných hesel nic nestojí. Pak se čeká 5 sekund a po každém dalším dvakrát déle, nejvýš
  5 minut. Správné heslo počítání skončí, jinak se na něj zapomene po hodině. Restart ho smaže.
- Všechna zařízení dohromady mají 60 špatných hesel a každou minutu jedno navíc. Posledních
  20 z nich je jen pro toho, kdo se zatím nespletl.
- Jedno zařízení tak za den zkusí asi 300 hesel, všechna dohromady nejvýš 1500. Proto má smysl
  heslo, které není v žádném slovníku.
- Kdo se ještě nespletl, přihlásí se, i když heslo hádá najednou asi dvacet adres. Kdo se jednou
  přepsal, toho zdrží už pět takových adres, a to až hodinu; restart to hned uvolní.
  Kdo je přihlášený, toho se nic z toho netýká.

Zařízení se pozná podle adresy, u IPv6 podle její sítě (/64). S `MENU_PUBLIC_HOST` platí poslední
adresa v hlavičce `X-Forwarded-For`, kterou tam píše proxy (Traefik a Caddy samy, nginx
s `$proxy_add_x_forwarded_for`). Bez `MENU_PUBLIC_HOST` vypadají za proxy všechny telefony jako
jedno zařízení, proto ho tam nastavte. Port 8080 proto nezpřístupňujte mimo server: kdo se dostane
k aplikaci mimo proxy, může se vydávat za mnoho zařízení. Limit pro všechny ale platí i pro něj.

Když je před proxy ještě jedna, nebo když Docker adresy přepisuje (třeba u IPv6), vypadají všechna
zařízení jako jedno a kdo hádá, zdrží i ostatní. Pozná se to v logu: každé špatné heslo tam má
řádek `a wrong password` s adresou, a ta je pak u všech stejná.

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

Co server potvrdí, je zapsané na disku a přežije i výpadek proudu.

`/healthz` a stav kontejneru říkají jen to, že server odpovídá. Plný nebo poškozený disk na nich
vidět není, protože restart by ho neopravil a Traefik by nezdravý kontejner přestal ukazovat, takže
by nešly otevřít ani recepty. Hlídejte proto místo na disku zvlášť. Když dojde, číst jde
všechno dál, změny se odmítnou a nikdo nový se nepřihlásí; po uvolnění místa není třeba nic
restartovat.

## Aktualizace

Zálohujte data, v compose souboru změňte tag i digest a spusťte
`docker compose up -d`. Starší verze neotevře databázi, kterou už převedla novější.
Verze 0.2.0 databázi z 0.1 převede při prvním spuštění, zpátky na 0.1 se dá vrátit
jen ze zálohy. Zámky dnů v jídelníčku zmizí, plánování naplánované dny samo nemění.
Verze 0.3.0 databázi převede znovu, z 0.1 i z 0.2. Množství v receptech a nákupu
zůstanou stejná.
Verze 0.4.0 až 0.9.0 ji převedou z kterékoli starší, co je zaškrtnuté v nákupu, zůstane.
Od verze 0.7.0 se jídlu zapsanému v Doma ručně nevěří napořád (viz [Co je doma](#co-je-doma)).
Tomu, co tam máte z dřívějška, začne lhůta běžet dnem aktualizace.
Verze 0.8.0 k tomu srovná názvy surovin, které dřív vedla dvakrát; co je doma a co je v košíku, zůstane.

Aplikace je uložená v telefonu, proto se po aktualizaci serveru na chvíli ukáže stará
verze a pak se sama načte nová. Co má někdo zrovna rozepsané, nechá dopsat.

## Dnešek a vaření

Dnes ukáže naplánovanou večeři a co na ni ještě chybí koupit. Když žádná není, nabídne nejdřív
večeři z dalších dnů tohoto týdne, a když tam žádná není, rovnou tři jídla pro ty, kdo ten
den obvykle jedí. Podle čeho se vybírá, je nahoře a klepnutím se to změní; čas na vaření je
ve všední den ten, který jste naposledy zadali při plánování. Klepnutím na „pro rodinu · 3 porce“
se změní, kdo jí a kolik se vaří. Hosty přidá jedno klepnutí na „+1“ až „+4“.

- Ze tří jídel se vybírá klepnutím na fotku, ukázat na ni může i dítě. „Vrátit“ výběr zruší a ukáže
  zase ty samé tři. Jídla se liší: nemají stejnou skupinu, maso ani přílohu, pokud je z čeho
  vybírat (aplikace to ví jen o jídlech z importu s `--categories`). Přednost ale má, podle čeho se vybírá:
  u „Z toho, co je doma“ dostane odlišné jídlo místo jen tehdy, když je na něj doma skoro tolik
  surovin (o čtvrtinu míň), a u „Hlavně spotřebovat“ se využije ve všech třech, pokud je takových jídel
  dost. S volbou „Nemusí, klidně i něco nového“ je poslední ze tří tip na nové jídlo; jindy se tipy na Dnes nenabízejí. Když si ho
  vyberete, stane se z něj vaše jídlo, i kdybyste pak výběr vrátili.
- „Nic z toho“ přinese další tři. Každé z těch odmítnutých se pak nabízí o něco méně často, ale jen
  o třetinu toho, co po „Něco jiného“ u jednoho jídla: není jasné, které z nich vám nebylo po chuti.
  O jídlech, která jste nevybrali, protože vyhrálo jiné z té trojice, to neříká nic.
- Oba telefony nabízejí na dnešek ty samé tři: kdo přijde druhý, vidí, z čeho už vybírá ten první,
  a vybrat může kterýkoli. Jiná tři („Nic z toho“, jiná odpověď nahoře) platí pro oba. Otevřená
  nabídka se obnovuje sama do patnácti vteřin, takže ukáže i to, že už druhý vybral. Klepnutí na
  jídlo, které se mezitím přestalo nabízet, nic nenaplánuje a řekne to. „Po jednom“ je jen pro
  jeden telefon.
- „Poslat“ otevře odeslání zprávy s otázkou „Co dnes k večeři: Guláš, Kari, nebo Pizza?“. Odpovědět
  jde zprávou nebo klepnutím na jídlo na druhém telefonu.
- Nabídnuté tři zůstanou, dokud se nerozhodnete nebo neskončí den. Co na ně chybí, se pokaždé
  zjistí znovu. K večeřím z dalších dnů vede „Z plánu“. Když už na dnešek večeře je, ukážou se místo ní
  jen ty tři, které někdo poslal; „Nechat, jak je“ je ukončí na obou telefonech.
- „Pak chybí: rýže na pátek“ u nabídnutého jídla znamená, že by spotřebovalo jídlo pro pozdější večeři.
  Bez dne je to jídlo pro dnešní naplánovanou večeři, kdyby se místo toho přesunula.
- „Po jednom“ nabízí jídla jedno po druhém i s tím, kdy byla naposledy a co se jimi spotřebuje. Tam se dá
  říct „Děti to nejedí“. „Tři najednou“ vede zpátky.
- „Nestíháme“ v „Něco jiného“ rovnou naplánuje něco rychlého, na co není potřeba nakupovat (sůl, olej
  a podobné se nepočítají). Prohodí dnešek s večeří z dalších dnů tohoto týdne, na kterou je všechno
  koupené a která je do hodiny a aspoň o čtvrt hodiny kratší. Když taková není nebo je z toho, co je doma,
  něco jiného hotové o víc než deset minut dřív, vybere jiné jídlo: něco do 30 minut, jinak nejkratší
  do hodiny, vždycky ale kratší než to naplánované, a co bylo v posledních dnech, až když nic jiného
  nezbývá. Naplánovaná večeře se pak přesune na nejbližší volný den tohoto týdne.
  Když žádný není, vyřadí se a na koupené maso se Dnes zeptá. „Vrátit“ dá všechno zpátky.
- Když nic takového není, řekne to a nabídne jídlo do 30 minut, na které toho chybí nejmíň a které netrvá
  déle než dnešní večeře, nebo „Dnes nevaříme“.
  Jídlo koupené na další dny „Nestíháme“ nikdy nevezme.
- Druhé „Nestíháme“ ten večer nahradí jen to rychlé jídlo. Naplánovaná večeře zůstane, kam se přesunula,
  a „Vrátit“ ji vrátí na dnešek. To platí na obou telefonech do konce dne, dokud dnešek nebo ten druhý
  den nezmění jídlo.
  Když se vyřazená večeře mezitím znovu naplánuje, vrátí se odtamtud. Hosté, které někdo k přesunuté večeři
  přidal, zůstanou u svého dne.
- „Něco jiného“ dál nabídne prohodit dnešek s jednou ze dvou večeří z dalších dnů tohoto týdne,
  přednostně s tou, na kterou je víc jídla doma. Když na dnešek nic naplánované není, zůstane
  ten druhý den volný. „Vrátit“ dá obojí zpátky. Večeře, kterou by dostaly děti a nejedí ji,
  se k prohození nenabídne.
- „Z toho, co je doma“ nabízí od jídla, na které je doma nejvíc surovin. Sůl, olej a podobné se
  nepočítají a jídla, na která by se muselo koupit víc než dvě třetiny surovin, se neukážou.
  Když nic nezbývá, řekne to. Při plánování týdne se v tom případě nabídne i jiné jídlo.
- „Vařit“ otevře recept po krocích. Dlouhý odstavec se rozdělí mezi větami. Rozdělané vaření zůstane
  v telefonu na stejném kroku, i když se zamkne nebo stránka načte znovu, a jde to dál i bez
  spojení. Když se ta večeře mezitím zruší nebo vymění, aplikace se k ní po otevření sama nevrací.
  „Suroviny“ ukážou množství pro ten večer. Pod krokem je množství surovin, o kterých mluví
  („mouka 40 g“); když se dávají na víckrát, je u nich „celkem“. Když krok sám říká, kolik
  („lžíci mouky“, „polovinu másla“, „dvě vejce“), nebo když může jít o víc surovin („maso“
  u kuřete a slaniny), neukáže se nic, a to u té suroviny v celém receptu. Ani u postupu
  napsaného úplně bez háčků a čárek.
- „Uvařit i na zítra“ naplánuje tutéž večeři na dva večery: vaří se jednou a druhý den se jen ohřeje.
  Tlačítko je vidět u jídel, která druhý den chutnají stejně (dlouho vařená, polévky, omáčky). U ostatních je
  po klepnutí na počet porcí a v Týdnu pod tužkou u dne. Nákup i recept počítají porce obou večerů
  dohromady v den vaření, na druhý večer už nic nechtějí. Co je koupené, se odečte. Když na druhý večer
  už něco je, zeptá se, jestli to přesunout, nebo vyřadit. „Uvařit jen na dnešek“ to zruší.
  „Nestíháme“ odloží oba večery najednou; druhý večer ho nemá, tam stačí ohřát.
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
- Když je na dnešek večeře naplánovaná a přes „Něco jiného“ a „Nabídnout jiná jídla“ vyberete
  jinou, zeptá se, jestli tu původní přesunout, nebo vyřadit. „Vrátit“ dá všechno zpátky.
- Den po večeři se Dnes zeptá, jaké to bylo, jakmile je jasné, co bude dnes: „Dáme si častěji“,
  „Občas“, „Už ne“. Odpovídat nemusíte, další den otázka zmizí. „Už ne“ jídlo přestane nabízet,
  mezi recepty ale zůstane a naplánovat se dá. Změnit se to dá na receptu v řádku „Jak často?“.
- „Nakonec jsme nevařili“ u té otázky řekne, že ta večeře nebyla. Nepočítá se jako snědená,
  a co je na ni koupené, je dál doma podle stejných pravidel jako po zrušené večeři, takže maso
  a ryby jen svých pár dnů. Jedním klepnutím jde večeře na nejbližší volný den tohoto týdne, kdo
  ten večer jí a kolik se vaří, si vezme s sebou. „Vrátit“ dá zpátky večeři i jídlo.
  Když se jídlo mezitím změnilo, vezme si ta večeře svůj díl z toho, co je doma teď; seznam se
  pak může zeptat jednou navíc, ale nic nezapomene. Když jste ji ten jiný večer už měli, nevrátí
  se nic. Na starší večeře, nejdéle šest dnů zpátky, a na ty, na které se Dnes neptá, je v Týdnu
  u dne tlačítko „⋯“. Tam jde i odpověď vrátit nebo doplnit. Hodnocení, které mezitím někdo dal,
  je o jídle a zůstane. Když jste večeři ten den přesunuli nebo vyměnili, nic se nezmění.
  U večeře na dva večery zmizí i ten druhý. Když se nejedlo až ten druhý večer („Nakonec jsme to
  nejedli“), jídlo je uvařené a dá se dát ještě na jiný den, do tří dnů po vaření.
- Včerejší večeři jde dát na dnešek jedním klepnutím, i když už je na dnes něco naplánované.
  „Zbylo, dáme si to dnes“ (do tří dnů po vaření) dá na dnešek zbytek k ohřátí a nic se na něj
  nekupuje. „Dáme si to dnes“ po „Nakonec jsme nevařili“ ji naplánuje uvařit. Obojí je i pod „Něco
  jiného“ a u nabídnutých tří („Z plánu“, „Včerejší“). Dnešní večeře se přitom přesune na nejbližší
  volný den tohoto týdne; když žádný není, vyřadí se. Dnes to řekne a „Vrátit“ dá zpátky obě.
  Kdo dnes jí a kolik se vaří, zůstane u dneška. Když jsou na tom druhém dnu jiní lidé nebo
  nastavený počet porcí, je to u přesunuté večeře napsané. U „Nestíháme“ je to stejně.
  Když dnešek mezitím někdo změnil, nepřesune se nic a telefon to řekne. Nevařená večeře jde
  přesunout i bez spojení, zbytek ne.
- Když se večeře zruší a maso nebo jiné rychle se kazící jídlo už je koupené, Dnes se jednou
  zeptá, co s ním: na každé maso a rybu zvlášť, na všechno ostatní najednou. Zeptá se i tehdy,
  když se ho uvaří míň a zbude aspoň na porci. Na jídlo, se kterým počítá jiná naplánovaná
  večeře, se neptá.
  - „Brzy uvaříme“: jídla s ním se nabízejí přednostně, ve všední dny ale ne ta nad hodinu.
  - „Dali jsme do mrazáku“: zůstane v Doma půl roku a už se na něj nikdo neptá.
  - „Už nemáme“: zmizí z Doma i z košíku a nákup ho zase napíše. Platí to pro všechno, co toho
    bylo, i když je na to mezitím naplánovaná večeře. Co jste mezitím koupili znovu, zůstane
    a telefon to řekne.
- Když je na zítřejší večeři maso nebo ryba z mrazáku, Dnes to připomene: „Na zítra vyndat
  z mrazáku“. Pozná to podle odpovědi „Dali jsme do mrazáku“ a u toho, co se kupuje mražené,
  podle názvu („mražené filé“); rybí prsty a jiné, co se peče rovnou, vynechá. „Vyndáno“ řádek
  schová na obou telefonech, „Vrátit“ ho zase ukáže. Když se zítřejší večeře změní, změní se
  i řádek. Vyndané maso, na které pak večeře nebude, už se za zmražené nepočítá: vydrží tři dny
  jako čerstvé a Dnes se zeptá, co s ním. Upozornění aplikace neposílá.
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
týden“. „Naplánovat rovnou“ vybere celý týden naráz a hned ho zapíše; ve všední dny vynechá jídla
nad hodinu, pokud je z čeho vybírat jiného. Když je jídel málo a některé je v týdnu víckrát, řekne to. Rozdělané plánování
si pamatuje telefon do konce dalšího dne, přežije tedy i zavření stránky nebo výpadek spojení.

- Co jste měli, vrátí se obvykle až asi za šest týdnů, když je z čeho vybírat (aspoň
  60 jídel, která se na daný den hodí). S menším výběrem se čekání plynule zkracuje:
  se 30 jídly na tři týdny, s deseti na jeden.
- Na co nebyla chuť, to se při velkém výběru asi tři týdny skoro nenabízí a po sedmi
  týdnech je to zapomenuté. „Něco jiného“ na stránce Dnes platí polovičně a „Nic z toho“ šestinou
  na každé ze tří jídel. Jídlo nad hodinu
  odmítnuté ve všední den se na víkend nabízí dál.
- Stejné maso se v pěti dnech objeví nejvýš dvakrát a stejná příloha ne dva dny po
  sobě, pokud je jiná možnost. Aplikace to ví jen o jídlech z importu s `--categories`.
- Jídla ze stejné skupiny (v úpravě jídla „Podobná jídla“) se nenabízejí dřív než po
  dvou týdnech, pokud je z čeho vybírat.
- Co si chcete dát častěji, se po odpočinku nabízí přednostně, a na co se dlouho nedostalo, to
  taky. Jídla nad hodinu se ve všední dny nabízejí jen občas; úplně je vynechá „Do hodiny“
  v části „Čas a co je doma“.
- Jídla z toho, co je v českých obchodech čerstvé jen část roku, se mimo sezónu nabízejí jen výjimečně, na Dnes
  i při plánování, a v sezóně zase přednostně, protože na ně dlouho nedošlo. Rozhoduje měsíc, na který se
  vaří, ne dnešek. Aplikace to pozná ze surovin a na nic se neptá: medvědí česnek (březen až květen), chřest
  a rebarbora (duben až červen), mladé zelí a jahody (květen až červenec), třešně (červen, červenec), meruňky
  (červen až srpen), vodní meloun (červen až září), lišky, hřiby a jiné lesní houby (červen až říjen, bedly od
  července), blumy (červenec až září), kukuřice v klasu (červenec až říjen), švestky (srpen až říjen), dýně
  hokkaidó (září až leden), růžičková kapusta (říjen až únor). Počítá se jen to, co je v jídle hlavní: je v názvu,
  nebo je z něj nejvíc zeleniny. U ovoce navíc musí být aspoň 75 g nebo dva kusy na porci.
  Jídlo z masa nečeká na to, co je v názvu až za „s“, „se“ nebo „na“: žebírka s kukuřicí jsou po celý rok.
  Mražené, sušené a z konzervy žádnou sezónu nemají, a co už je doma, taky ne. V Jídlech se takové jídlo najde
  vždycky a co naplánujete sami, zůstane. Co chcete častěji nebo co má spotřebovat suroviny z Doma, se nabízí
  i mimo sezónu, jen o něco méně.
- Od prosince do února se častěji nabízejí polévky, guláše a dlouhé pečení, od června do srpna saláty a
  grilování. Pozná se to z názvu a z času vaření; na jaře a na podzim na tom nezáleží a nic nezmizí úplně.
- Dny, jedlíky i čas na vaření si aplikace pamatuje na příště. Dokud neví, kdo ten den jí,
  počítá s celou rodinou, a v domácnosti bez dětí se dvěma.
- Tipy na nová jídla se nabídnou jen s volbou „Přidat i něco nového“, nejvýš dva při
  jednom plánování. Uložením týdne nebo tlačítkem „Přidat mezi naše“ se z tipu stane vaše jídlo.
- Když už je naplánovaný příští týden, stránka Týden se otevře na něm: v neděli, a dřív jen tehdy,
  když v tomto týdnu žádná večeře nezbývá.
- Když stejný týden mezitím naplánuje někdo na druhém telefonu, nic se nepřepíše:
  u každého takového dne vyberete, co platí.
- Kolik je v domácnosti dospělých a dětí a kolik sní dítě, se zadává v nastavení.
  Když přijdou hosté nebo někdo chybí, změní se počet porcí jen pro ten večer: na stránce Dnes
  klepnutím na počet porcí, v Týdnu tužkou u dne, řádek „Vařit“. Nákup i recept se podle něj
  přepočítají.
- Když přijde někdo, kdo nejí maso, zaškrtnete tamtéž „Bez masa“. Na ten večer se pak nabízejí
  a vybírají jen jídla bez masa, uzenin, ryb, vývaru z masa, sádla a želatiny. Když jich je
  málo, aplikace to řekne a jídlo s masem mezi ně nedá. Co je naplánované, zůstane: jen se napíše,
  že má maso, a jiné se dá vybrat jedním klepnutím. Volba patří k večeru a s jídlem se nestěhuje.
- Jestli je jídlo bez masa, pozná aplikace ze surovin a z názvu. Kde se splete, opraví se to v úpravě
  jídla, řádek „Bez masa“. Je opatrná: „vývar“ nebo „burger“ bez dalšího slova počítá jako masový
  a jídlo, u kterého suroviny chybí nebo některou nezná, za bezmasé nepovažuje. Na syřidlo v tvrdých sýrech nehledí.

### Když se plány změní

„Přesunout“ na stránce Dnes, nebo v Týdnu tužka u dne a „Přesunout na jiný den“, nabídne
nejbližší dny. Na volný den se večeře přesune, s obsazeným se prohodí. „Dnes nevaříme“
ji dá na nejbližší volný den a dnešek nechá bez vaření. Kdo ten večer jí a kolik porcí se
vaří, zůstane u dne; volný den to převezme od večeře. Co je koupené, zůstane koupené,
i když se večeře přesune do jiného týdne: v tom případě přejde do Doma. Jen maso a ryby na večeři
o víc než tři dny později nestačí, nákup je napíše znovu a Dnes se zeptá, co s těmi koupenými. Co na ni ještě
chybí, je v seznamu toho týdne, kam patří.
Večeře vařená na dva večery se stěhuje celá, druhý večer pokud možno hned na další den. Když se vyřadí nebo
vymění, zmizí i druhý večer; při plánování týdne to řekne přehled a po uložení se dá všechno vrátit.
Samotný druhý večer jde dát jen na jeden ze tří dnů po vaření. „Vrátit“ dá zpátky všechno najednou.
Když jídelníček mezitím změnil druhý telefon, nic se nepřesune ani nevrátí a ukáže se, co platí.
Co je na večeři zaškrtnuté, se s ní vrátí taky. Jen když se mezitím přesunula do jiného týdne, zůstane
to jídlo v Doma a v košíku už není: na vrácenou večeři se s ním počítá stejně.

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
- Česnek, jarní cibulku a ředkvičky počítají recepty po kouscích, ale prodávají se po víc. U většího množství je
  proto i odhad, kolik toho vzít: `15 stroužků (2 palice)`, `10× (2 svazky)`. Počítá se dál v kouscích.
- „Jen na dnešek“ nad seznamem nechá jen to, co je potřeba na dnešní večeři, a věci, které
  jste přidali sami: ty žádný den nemají a čekají na nejbližší nákup. Kolik je toho na jindy,
  je napsané hned pod tím. Druhý den je zase vidět všechno.
- U čerstvého masa a ryb, které by do večeře nevydržely, kdyby se koupily dnes, je pod názvem
  třeba „na pátek, kupte později nebo zamražte“. Ryby počítá aplikace na dva dny, maso na tři.
  Na seznamu zůstávají a koupit jdou hned. U mraženého, konzerv a toho, co máte zařazené
  v Mraženém, se nic neukazuje.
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
  večeře by ho pak neprávem nenapsala. Když zůstal neuklizený nákup z minulého týdne,
  Nákup na to upozorní a „Uklidit“ ho uklidí rovnou.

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
  Verze 0.1 přesunuté jídlo od ručně zapsaného nerozlišovala, platí proto totéž co pro ručně
  zapsané.
- Když se večeře prohodí nebo zruší, co se nesnědlo, počká na další večeři, nejdéle 14 dní
  po té původní nebo po přesunutí do Doma. Maso a ryby jen tři dny po té původní, pokud nejsou
  v mrazáku nebo označené ke spotřebování. Potom jsou v „Asi už došlo“ a nákup je napíše znovu.
  Když se k nim včas nebo k mraženým přikoupí další, počítá se všechno jako čerstvé.
- Co se snědlo, zmizí. Jen trvanlivé, koření a nápoje se přesunou do sbalené části „Asi už
  došlo“ a zmizí po 14 dnech. „Ještě je“ u takového zbytku z nákupu platí na jednu další večeři,
  ať je na ni potřeba kolik chce, nejdéle 14 dní, „Máme vždycky“, dokud to neodeberete.
- Co napíšete ručně, se počítá na 4 večeře, nejdéle 14 dní; trvanlivé a mražené nejdéle
  60 dní, maso a ryby na jednu večeři a tři dny. Doma ukazuje, na kolik večeří to ještě je.
  Potom je to v „Asi už došlo“ a nákup to napíše znovu, s tlačítkem „Ještě je“: jedno klepnutí
  a počítá se zase na 4 večeře od začátku. U masa a ryb se neptá. Lžíce se za večeři nepočítá.
  Co k tomu přikoupíte, se počítá zvlášť, podle množství a nejdřív na večeře, na které se kupovalo.
- Na sůl, olej, mouku, ocet, koření a podobné z vašich receptů se Nákup jednou zeptá, na
  nejčastější nejdřív. Co máte doma vždycky, přejde do Doma natrvalo. Když přibude jídlo s další
  takovou surovinou, zeptá se jen na ni. Později to jde doplnit i odebrat dole na stránce Doma.
  Dokud se nezeptá, je taková surovina v nákupu, ale Dnes ji mezi chybějícími neukazuje.
- Když něco došlo dřív, než si aplikace myslí, dejte v Nákupu dole v „Doma už je“ „Koupit“.
  Surovina se vrátí na seznam. Co máte vždycky, je po uklizení nákupu zase vždycky.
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

Další známé omezení: když telefon ohlásí nákup se zpožděním, z nákupu se mezitím vařilo
a pak jeho zaškrtnutí zrušíte, může na seznamu chybět tolik, kolik ty večeře snědly.

Když zrušíte zaškrtnutí, z kterého se už vařilo, a potom řeknete, že se nevařila jiná
večeře, může si aplikace říct o jídlo navíc, i když ho máte doma.

Když jídlo odeberete z kuchyně ručně, aplikace může myslet, že kus z něj ještě leží
v košíku. Stává se to vzácně, hlavně po „Nakonec jsme nevařili“ nebo po opožděném nákupu.

Když koupíte jeden kus pro dvě jídla, z nichž jedno ho chce bez množství (jen „brokolice“),
to druhé odložíte a kus celý uvaříte, může si aplikace myslet, že trochu ještě zbylo,
a příštímu jídlu bez množství ho do nákupu nenapíše.

Zaškrtnutí nerušte u nákupu, z kterého se vařilo už před víc než 14 dny: aplikace pak může
jídlo z něj považovat za nesnědené.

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
  Taky hrst, kapka, snítka, větvička, lístek, kousek, sáček, kelímek, sklenice, hlávka, palička, šálek a `cm`.
- Čísla: `2`, `1,5`, `1/2`, `½`, `¼`, `¾`, `⅓`, `⅔`, `půl`. Číslo bez jednotky znamená kusy, `špetka soli`
  je jedna. Z rozmezí `2–3 stroužky` platí větší číslo a `cca` se vynechá.
- Poznámka je to, co následuje za první čárkou nebo závorkou, a taky „podle chuti“, „na ozdobu“,
  „není nutné“ a podobně.
- Nadpis končí dvojtečkou (`Na omáčku:`). V receptu je vidět, do nákupu nepatří, stejně jako
  „Ingredience (4 porce)“.
- Řádek bez srozumitelného množství zůstane, jak je napsán.

Recept z webu není potřeba přepisovat. V „Přidat jídlo“ ho vložte celý do pole „Vložit celý recept“:
rozdělí se na název, dobu, porce, suroviny a postup, které před uložením projdete. Co už je
v polích napsané, zůstane. Stejně se rozdělí, když ho celý vložíte do prázdných Surovin nebo Postupu.
Když je v textu dvakrát „Suroviny“ a postup, vezme se první část a aplikace to řekne: druhý recept
do jídla nepatří, krém na dort dopište. Recept může mít nejvýš 200 surovin.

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
jídla, která někdo upravil v aplikaci, nechá být. Kde se nic neliší, nic nezmění.
Jídlo, kterému někdo v aplikaci vyměnil nebo otočil fotku, se počítá jako upravené.
Jídlo, které jste v aplikaci odebrali, přidá znovu.

`--tips SOUBOR` přidá tipy na nová jídla ve stejném formátu jako `recipes.json`.
`"meatless": true` nebo `false` u jídla řekne, jestli je bez masa; bez toho se to
pozná ze surovin.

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

`tests/random.rs` posílá serveru náhodné požadavky. Běžně jen pár sekund, pokaždé stejné; hledat déle
jde takhle (při chybě vypíše číslo, se kterým se dá zopakovat jako `MENU_RANDOM_SEED`):

```sh
MENU_RANDOM_SECONDS=600 MENU_RANDOM_SEED=1000 cargo test --release --test random
```

Dlouhá simulace nakupuje a vaří celé roky za tisíce vymyšlených domácností a hlídá, že na žádnou
večeři nechybí jídlo, které nákup nenapsal. V CI běží jen její krátká část, celá trvá desítky minut:

```sh
cargo test --release --lib -- --ignored
```

Známé bezpečnostní chyby v knihovnách hledá každý týden a při změně `Cargo.lock` workflow
Advisories přes `cargo deny check advisories`. Výjimky s důvodem patří do `deny.toml`. Po 60 dnech
bez commitu ho GitHub vypne a pošle o tom e-mail.

Vydání: zvedněte `version` v `Cargo.toml`, spusťte `cargo check` (zapíše novou
verzi do `Cargo.lock`), commitněte oba soubory, a až CI na `main` projde,
otagujte commit `vX.Y.Z`. Workflow otestuje obě platformy a
zveřejní `ghcr.io/kadledav/menu:X.Y.Z`; už vydaný tag nepřepíše.

Video v nápovědě je natočené skriptem na vymyšlených jídlech a obrázky si kreslí sám. Když se změní vzhled
aplikace, natočí ho znovu jeden příkaz. Potřebuje nainstalovaný Playwright s WebKitem, `ffmpeg` s libx264 a `cc`:

```sh
cargo build --release
PLAYWRIGHT=cesta/node_modules/playwright-core node tools/video/record.mjs
```

Zapíše `web/video/help.mp4` a `web/video/help.jpg`, dohromady nejvýš 2 MB. Texty nápovědy jsou
v `web/js/views/help.js`, další oddíl je další položka v `SECTIONS`.

## Licence

[MIT](LICENSE). Licence knihoven jsou v [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)
a v image v `/licenses`.
