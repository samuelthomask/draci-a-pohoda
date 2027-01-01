# Draci a pohoda

Updater našeho modpacku (Minecraft 1.20.1, Forge). Kdo pack nemá, tomu ho nainstaluje celý od nuly do Modrinth App, Prism Launcheru nebo oficiálního launcheru. Kdo ho má, vybere složku hry, updater stáhne změněné mody a cizích se nedotkne. Hru spouští přes hráčův launcher.

*Updater for our modpack. Choose your game folder and it downloads what changed. It does not start the game.*

Stránka: https://samuelthomask.github.io/draci-a-pohoda/

**[Stáhnout instalátor / Download](https://github.com/samuelthomask/draci-a-pohoda/releases/latest)** (Windows 10 a 11, 1,4 MB)

Instalátor není podepsaný, Windows proto může varovat před neznámým vydavatelem.

## Nová verze packu

Jednotlivé mody, resource packy a shadery přidává správce přímo v aplikaci v záložce Katalog. Takové změny jdou rovnou na GitHub, proto před ruční úpravou vždycky nejdřív `git pull`.

Větší změny ze složky:

1. Rozbal nový `.mrpack` do složky.
2. Napiš změny do `zmeny.json`: `{"cs": ["…"], "en": ["…"]}`
3. `node tools/pack.mjs <složka> <verze> zmeny.json`
4. Nahraj složku `pack` na GitHub. Hráčům okno vyskočí při dalším spuštění.

Sady v záložce Nastavení vezmeš ze své hry: `node tools/nastaveni.mjs <složka hry>`, potom znovu krok 3.

Upravené nastavení patří do `pack/files/config`. Kdo si soubor sám změnil, tomu zůstane jeho.
Updater stahuje mody přímo z Modrinthu a CurseForge. Mod, který je jen na CurseForge, dostane číslo souboru do `tools/curseforge.json`. Bez něj ho hráč stahuje ručně. Když autor stahování cizími programy zakázal, dej k němu `byHand: true`: hráči se otevře stránka a updater si soubor vezme ze Stažených souborů. Balíček, ze kterého jsme jen něco vyhodili, má `edited: true` a updater ho z originálu upraví u hráče.

Nastavení pro nové hráče je v `pack/zaklad.zip`, soubory převzaté z packu Wings of Berk se stahují z jeho originálu.

## Sestavení

`node tools/sestav.mjs` udělá `Draci a pohoda - instalace.exe`, testy `cargo test` ve složce `src-tauri`.

Mody patří svým autorům. V `pack/files/mods` leží jen ty, které nemají odkaz jinde a jejichž licence šíření dovoluje: Albino Icon, All The Leaks, Book of Dragons Wingsuits a Boss Intros (MIT), Configured (LGPL 3.0), Craftable Name Tag (AFL 3.0). Dračí opravy jsou naše (MIT). Písma: Grenze Gotisch a Alegreya Sans (OFL). Popisy modů převádí knihovna marked (MIT).

## Nová verze updateru

1. Zvedni verzi v `src-tauri/tauri.conf.json` a `src-tauri/Cargo.toml`, potom `node tools/sestav.mjs`.
2. Nahraj změny na GitHub.
3. `node tools/vydat.mjs poznamky.md` vydá instalátor a zapíše jeho otisk do `pack/pack.json`. Ten nahraj taky, updater se hráčům nabídne sám.
