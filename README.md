# menu

*What's for dinner? A small self-hosted app for one household: it picks tonight's
dinner or a whole week from your own list of meals, makes the shopping list and
shows recipes. One Rust binary with SQLite, one shared password, a mobile web UI
in Czech. MIT licensed.*

Co k večeři? Malá aplikace pro jednu domácnost, která běží na vlastním serveru.

- Vybere večeři na dnešek, nebo s vámi den po dni projde celý týden: „Beru“, nebo „Nemáme chuť“.
- Umí počítat s tím, kdo jí (dva nebo rodina), s časem na vaření, s tím, co je doma,
  a s tím, co je potřeba spotřebovat.
- Sestaví nákupní seznam a ukáže recept přepočtený na počet porcí.
- Nákup a Doma se na všech telefonech samy obnovují, takže nakupovat můžou dva najednou.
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

## Plánování týdne

Tlačítko „Naplánovat týden“ se zeptá, které dny a kdo jí, a pak nabízí jedno jídlo
po druhém. Do jídelníčku se nic nezapíše, dokud na konci neklepnete na „Uložit
týden“. Rozdělané plánování si pamatuje telefon do konce dalšího dne, přežije tedy
i zavření stránky nebo výpadek spojení.

- Co jste měli, vrátí se obvykle až asi za šest týdnů, když je z čeho vybírat (aspoň
  60 jídel, která se na daný den hodí). S menším výběrem se čekání plynule zkracuje:
  se 30 jídly na tři týdny, s deseti na jeden.
- Na co nebyla chuť, to se při velkém výběru asi tři týdny skoro nenabízí a po sedmi
  týdnech je to zapomenuté. „Něco jiného“ na stránce Dnes platí polovičně.
- Stejné maso se v pěti dnech objeví nejvýš dvakrát a stejná příloha ne dva dny po
  sobě, pokud je jiná možnost. Aplikace to ví jen o jídlech z importu s `--categories`.
- Jídla ze stejné skupiny (v úpravě jídla „Podobná jídla“) se nenabízejí dřív než po
  dvou týdnech, pokud je z čeho vybírat.
- Tipy na nová jídla se nabídnou jen s volbou „Přidat i něco nového“, nejvýš dva při
  jednom plánování. Uložením týdne nebo tlačítkem „Přidat mezi naše“ se z tipu stane vaše jídlo.
- Když stejný týden mezitím naplánuje někdo na druhém telefonu, nic se nepřepíše:
  u každého takového dne vyberete, co platí.
- Kolik je v domácnosti dospělých a dětí a kolik sní dítě, se zadává v nastavení.

## Co je doma

- Nakoupené suroviny vystačí na tolik večeří, na kolik se kupovaly, na další se koupí
  znovu. Když se večeře prohodí nebo zruší, co se nesnědlo, počká na další večeři,
  nejdéle 14 dní po té původní nebo po přesunutí do Doma.
- Co se snědlo, se přesune do části „Asi už došlo“ a po 14 dnech samo zmizí.
  Tlačítkem „Ještě je“ zůstane natrvalo.
- Co napíšete ručně, zůstane, dokud to neodeberete.
- Na sůl, olej, mouku, koření a podobné se Nákup jednou zeptá. Co máte doma vždycky,
  přejde do Doma natrvalo. Později to jde doplnit dole na stránce Doma.
- Klepnutím označíte, co je potřeba spotřebovat. Výběr večeře to pak nabídne.
- Různé tvary slova jsou jedna surovina (`mrkev`, `2 mrkve`). Místo obecné
  suroviny stačí doma její běžný druh (červená cibule místo cibule, hladká mouka
  místo mouky). Kde si aplikace není jistá, surovinu radši napíše do nákupu.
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
- Čísla: `2`, `1,5`, `1/2`, `½`, `¼`, `¾`. Číslo bez jednotky znamená kusy.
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
