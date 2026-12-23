# menu

*What's for dinner? A small self-hosted app for one household: it picks tonight's
dinner or a whole week from your own list of meals, makes the shopping list and
shows recipes. One Rust binary with SQLite, one shared password, a mobile web UI
in Czech. MIT licensed.*

Co k večeři? Malá aplikace pro jednu domácnost, která běží na vlastním serveru.

- Vybere večeři na dnešek nebo na celý týden z vašeho seznamu jídel.
- Umí počítat s tím, kdo jí (dva nebo rodina), s časem na vaření a s tím, co je doma.
- Sestaví nákupní seznam a ukáže recept přepočtený na počet porcí.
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
chybějící fotku. S `--update` přepíše i recept a fotku tím, co je v souborech.
Jídlo, které jste v aplikaci odebrali, přidá znovu.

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
