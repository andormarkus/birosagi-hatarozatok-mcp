# Bírósági határozatok MCP

Az [anonimizált bírósági határozatok nyilvános keresőjét](https://eakta.birosag.hu/anonimizalt-hatarozatok) teszi
elérhetővé a Claude asztali alkalmazásban (és más, MCP-t ismerő programokban). Magyarul kérdezhet, a Claude keres,
összefoglalja a találatokat, és megadja a határozatok PDF-jének linkjét.

**Nem hivatalos projekt:** nincs kapcsolatban a magyar bíróságokkal, az Országos Bírósági Hivatallal vagy a
birosag.hu üzemeltetőjével.

## Mit lehet kérdezni?

- „Milyen szempontok szerint állapítják meg a sérelemdíj összegét egészségügyi műhiba esetén?”
- „Keress kúriai ítéleteket a munkáltatói azonnali hatályú felmondásról 2020 óta.”
- „Mikor tekintették tisztességtelennek a fogyasztói kölcsönszerződés egyoldalú szerződésmódosítási kikötését?”
- „Milyen esetekben állapítottak meg jogos védelmet testi sértésnél?”
- „Mely határozatok foglalkoznak a helyi iparűzési adó alapjának megosztásával?”
- „Keresd meg a Kfv.35187/2017/8 számú ügyet, és add meg a PDF linkjét.”

## Telepítés a Claude asztali alkalmazásba

1. Telepítse a [Docker Desktopot](https://www.docker.com/products/docker-desktop/), indítsa el, és hagyja futni.
   Nagyobb cégeknél a Docker Desktop fizetős előfizetéshez kötött, ellenőrizze a feltételeit.
2. Nyisson egy terminált (macOS: Terminál, Windows: PowerShell), és töltse le a programot:

   ```bash
   docker pull ghcr.io/andormarkus/birosagi-hatarozatok-mcp:latest
   ```

3. A Claude alkalmazásban nyissa meg a **Settings → Developer → Edit Config** menüpontot. Megnyílik a
   `claude_desktop_config.json` fájl helye.
4. Másolja be a fájlba az alábbit. Ha a fájlban már van `mcpServers` rész, csak a `birosagi-hatarozatok` bejegyzést
   tegye bele a meglévők mellé.

   ```json
   {
     "mcpServers": {
       "birosagi-hatarozatok": {
         "command": "docker",
         "args": [
           "run", "-i", "--rm",
           "-v", "birosagi-hatarozatok-data:/data",
           "ghcr.io/andormarkus/birosagi-hatarozatok-mcp:latest",
           "--stdio"
         ]
       }
     }
   }
   ```

5. Mentse a fájlt, lépjen ki teljesen a Claude alkalmazásból, majd indítsa újra.
6. Kérdezzen rá például: „Keress bírósági határozatokat a sérelemdíjról.” Az első használatkor a Claude engedélyt
   kérhet az eszközök futtatásához.

Ha a Claude nem találja a `docker` parancsot, a `"command"` értékébe írja be a teljes elérési útját (macOS-en
általában `/usr/local/bin/docker`). Frissíteni a 2. lépés megismétlésével lehet.

## Privát, üzemeltetett változat

Ha nem szeretné maga telepíteni és futtatni, kis havidíjért privát, üzemeltetett változat is elérhető: nem kell hozzá
Docker, és a frissítésekről a szerző gondoskodik. Érdeklődni a
[GitHub issue-k között](https://github.com/andormarkus/birosagi-hatarozatok-mcp/issues) lehet; ezek nyilvánosak,
ezért ne írjon bele bizalmas adatot.

## Amit nem tud

- Csak a **közzétett** határozatokat találja meg.
- A találatokban szereplő összefoglaló és részlet **nem a határozat teljes szövege**. A program a PDF-eket nem
  tölti le és nem olvassa; a linket adja meg.
- A találati lista **hiányos lehet**: a keresés szavakra épül, és a forrásoldalnak is vannak korlátai.
- Régebbi PDF-ek lehetnek szkennelt képek, amelyeket a Claude nem feltétlenül tud elolvasni.
- **Idézés előtt mindig ellenőrizze a PDF-et.** A Claude tévedhet.
- **Nem jogi tanácsadás.** Jogi ügyben forduljon szakemberhez.

**Adatvédelem:** a keresőszavak az eakta.birosag.hu oldalra, a beszélgetés pedig a Claude szolgáltatójához kerül.
Ne írjon a kérdésbe ügyfélnevet vagy más bizalmas adatot.

## Beállítások

Környezeti változók; a Claude konfigurációjában `"-e", "NÉV=érték"` formában, a képfájl neve elé írhatók.

| Változó | Alapérték | Jelentés |
|---|---|---|
| `PAGE_SIZE` | `25` | Találatok száma oldalanként (legfeljebb 100) |
| `ANY_OF_MAX` | `10` | Egy keresésben megadható megfogalmazások száma |
| `LOOKUP_LIMIT` | `30` | Szűrőértékek keresésekor visszaadott elemek |
| `SUGGESTION_LIMIT` | `5` | Javaslatok száma hibás érték esetén |
| `REQUEST_PAUSE_MS` | `1000` | Szünet a forrásoldalnak küldött kérések között |
| `REQUEST_TIMEOUT_SECS` | `90` | Egy kérés időkorlátja |
| `SEARCH_CACHE_SECS` | `600` | A válaszok megőrzési ideje a memóriában |
| `SEARCH_CACHE_ENTRIES` | `200` | A megőrzött válaszok száma |
| `CATALOG_REFRESH_SECS` | `86400` | A szűrőértékek frissítési ideje |
| `CATALOG_RETRY_SECS` | `300` | Újrapróbálás sikertelen frissítés után |
| `CATALOG_FIRST_LOAD_SECS` | `20` | Ennyit vár egy hívás az első betöltésre |
| `CATALOG_MIN_RATIO` | `0.8` | A régi listához képest ennél jóval rövidebb frissítést elveti |
| `BASE_URL` | `https://eakta.birosag.hu` | A forrásoldal címe |
| `USER_AGENT` | `birosagi-hatarozatok-mcp/<verzió>` | A kérésekben küldött azonosító |
| `DATA_DIR` | `/data` | A szűrőértékek mentésének helye |
| `PORT` | `23819` | HTTP port |
| `PUBLIC_HOST` | `localhost` | További engedélyezett Host fejléc HTTP módban |
| `RUST_LOG` | `info,rmcp=warn` | Naplózás részletessége |

## Fejlesztés

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo test --locked -- --ignored   # éles keresés a forrásoldalon

docker build -t birosagi-hatarozatok-mcp:dev .
docker run --rm -p 127.0.0.1:23819:23819 -v birosagi-hatarozatok-data:/data birosagi-hatarozatok-mcp:dev
```

HTTP módban az MCP végpont `http://localhost:23819/mcp`, az állapotellenőrzés `/health`. **Nincs beépített
bejelentkezés**, ezért ne tegye ki az internetre védelem nélkül. A működés és a tervezési döntések leírása:
[docs/design.md](docs/design.md).

### Verziók

A `main` ágra kerülő minden módosítás (PR) új kiadást készít: `v0.1.0`, `v0.1.1`, … a hozzá tartozó GitHub release-zel
és képfájllal. A `latest` címke mindig a legújabbat jelöli. Egy adott verzió rögzítéséhez a `latest` helyére a
verziószámot írja, például `ghcr.io/andormarkus/birosagi-hatarozatok-mcp:0.1.3`. Új fő- vagy alverzió a `Cargo.toml`
`version` mezőjének emelésével indítható (a `Cargo.lock` frissítésével együtt).

## Licenc

[PolyForm Internal Use 1.0.0](LICENSE). Közérthetően:

- Magánszemély vagy cég a saját belső munkájához **változtatás nélkül vagy saját igényeire átalakítva használhatja**.
- **Továbbadásához, eladásához, illetve ráépülő termék vagy szolgáltatás kínálásához a szerzőtől külön licenc kell.**
- Külön licencet a [GitHub issue-k között](https://github.com/andormarkus/birosagi-hatarozatok-mcp/issues) kérhet.

Ez csak összefoglaló, a [LICENSE](LICENSE) szövege az irányadó.

## English

An unofficial MCP server to search the public anonymised Hungarian court rulings at eakta.birosag.hu; not affiliated
with the courts or birosag.hu. It returns summaries and PDF links, never the full text. Results may be incomplete,
so check the PDF before citing; this is not legal advice.

Run it in the Claude desktop app with the configuration above. It offers three read-only tools: `search_guide`,
`search_rulings` and `lookup_filter_values`.

A private hosted version is available for a small monthly fee, with no installation needed: ask through
[GitHub issues](https://github.com/andormarkus/birosagi-hatarozatok-mcp/issues).

Licensed under [PolyForm Internal Use 1.0.0](LICENSE): you may use and adapt it for your own internal work.
Distributing or selling it, or offering a product or service built on it, needs a separate licence from the author
(ask through GitHub issues). The LICENSE text prevails.
