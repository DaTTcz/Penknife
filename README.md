<p align="center">
  <img src="ikony/penknife-256.png" width="160" alt="Penknife">
</p>

<h1 align="center">Penknife</h1>

<p align="center">
  <a href="https://www.paypal.com/paypalme/DaTTcz">
    <img src="https://img.shields.io/badge/%E2%9D%A4%EF%B8%8F_Podpo%C5%99_projekt-PayPal-ffc439?style=for-the-badge&logo=paypal&logoColor=ffc439&labelColor=003087" alt="Podpořit přes PayPal">
  </a>
  &nbsp;&nbsp;
  <a href="https://ko-fi.com/dattcz">
    <img src="https://img.shields.io/badge/%E2%98%95_Ko--fi-dattcz-ff5e5b?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Podpořit na Ko-fi">
  </a>
</p>

<p align="center"><img src="ikony/vlajky/gb.svg" height="14" alt="GB"> <b>English</b> · <img src="ikony/vlajky/cz.svg" height="14" alt="CZ"> <a href="#cs">Čeština</a></p>

<a name="en"></a>

A program for the VEVOR Smart3 cutting plotter, a replacement for ExactCut. Prepare your drawing in Inkscape, the line colour decides what happens to it:

| Colour | Operation | Holder |
|---|---|---|
| red | cut | right, knife |
| blue | score | left, scoring tip |
| green | pen | left, pencil or pen |

Colours can also be assigned differently in the program. The specification is in [ZADANI.md](ZADANI.md) and the plotter communication in [PROTOCOL.md](PROTOCOL.md), both in Czech.

The window with the mat, SVG and image import, shapes, text, materials, path preview and sending to the plotter over USB or Bluetooth are done. On Linux both connections have been tried on the plotter, on Windows only on a simulated one so far.

## Download

Ready-made files are in [Releases](https://github.com/DaTTcz/Penknife/releases/latest).

| File | For | Updates |
|---|---|---|
| `.exe`, `.zip` | Windows, no installation | downloads and replaces itself |
| `.AppImage`, `.tar.gz` | any Linux, no installation | downloads and replaces itself |
| `.deb`, `.rpm` | Debian, Ubuntu, Mint, Fedora, openSUSE | new package from the release page |

The portable version just needs to be started. On Linux, make it executable first (`chmod +x`).

## Running from source

You need stable [Rust](https://rustup.rs) 1.95 or newer, and on Linux also the packages `build-essential`, `libwayland-dev` and `libxkbcommon-dev`.

```bash
cargo run --release
```

## USB permissions on Linux

To reach the plotter over USB without `sudo`, run `sudo usermod -aG lp $USER` and log in again. The Plotter window also offers the command for copying. The deb and rpm packages set this up during installation. Bluetooth needs no permissions.

## Using the program

- **Window:** the File, Plotter, Settings and Help menus are at the top, with Undo, Redo and other editing below them. The Import, Shapes, Text, Pen tool and Spirograph icons are on the left. Save HPGL and Send to plotter stay at the bottom right.
- **Import** an SVG drawing or an image with the button, with Ctrl+I, or by dragging a file onto the mat (dragging may not work on Wayland).
- **Shapes** offers 50 shapes with previews, from a rectangle to card suits, speech bubbles and ribbons. Rounding and the number of sides, points or teeth are changed on the right.
- **My shapes** are at the bottom of the same menu. Add them from an SVG, or from the mat with Add to my shapes. They are stored next to the program settings (`tvary.json`), so an update does not delete them.
- **Text** is typed on the right and the font is picked from those installed. Overlapping characters are merged into one outline.
- **Pen tool** (P) draws straight lines by clicking. Joining the first point makes a closed shape. Choose on the right whether a line is a cut, a score or a pen line, so a shape can be cut apart or scored. Points can be moved later.
- **Spirograph** draws patterns with gear wheels. Set the teeth of the ring and the wheel, the position of the hole and whether the wheel runs inside or outside, or pick a preset or Random. It is meant mainly for the pen and can still be edited after inserting.
- **Images** (PNG, JPG, WebP, BMP, GIF) are cut along the outline of the dark, light or opaque part. Sensitivity, smoothing and the distance of the cut from the edge are set on the right.
- Shapes, texts and images are saved in the project so that they stay editable after opening.
- **Mouse:** click selects, dragging moves, corners resize and the circle rotates. Shift adds to the selection, keeps a straight direction when moving and snaps to 15° when rotating.
- **Grid:** while Ctrl is held, pen drawing, points and moved objects (their top left corner) snap to the grid. The spacing of major and minor lines is set in the status bar. Minor lines are hidden when zoomed out, but Ctrl still snaps to them.
- **Repeat** makes more identical pieces of the selection in the chosen number of columns and rows.
- **Arrange** places the objects on the mat as tightly as possible by their outline. **Fill mat** repeats the selection as many times as it fits. The gap, distance from the edge and rotation can be set. Whatever lies inside another object or crosses it with a line, such as a fold or a cut-out, stays with it.
- **Several mats:** the bar above the mat switches between them (also Ctrl+PageUp and Ctrl+PageDown), adds and deletes them and moves the selection between them. Arranging can put what does not fit on further mats. Only the mat shown goes to the plotter and to HPGL. Each mat has its own material, a new one takes over that of the mat shown.
- **View:** the mouse wheel zooms, dragging with the right button pans.
- **Type of single lines:** select an object, click one of its lines (more with Shift) and choose cut, score or pen on the right. For example, three sides are cut and the fourth is scored. Delete removes only the marked line, the rest of the object stays.
- **Split into lines** turns each side of an object into a separate line that can be moved, rotated or deleted. **Join lines** joins the selected lines again where their ends touch.
- **Combined outline:** select several overlapping objects and choose Unite, Subtract (the others from the largest one) or Intersect on the right. The result can be split into the original objects at any time.
- **Mirror** works horizontally and vertically, for one object or the whole selection. It is handy for iron-on foil.
- **Keys:** Ctrl+D duplicates, H and V mirror, Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes, arrows move by 1 mm (by 10 mm with Shift), Delete deletes.
- **Plotter** in the top menu shows plotters on USB (they appear by themselves) and, after pressing Search, those with Bluetooth. Connect and disconnect the plotter here. The program remembers the last one, and the button above Save HPGL, where the connection state is always visible, connects it too.
- **Send to plotter** uses the connected plotter, or connects the last one first. Cutting starts only after you confirm it, and the connection stays open after the job.
- **My materials** in the right panel: add, edit and delete your own materials with force, speed and blade offset.
- **Settings** in the top menu: light or dark appearance and the language (Czech, English), both can follow the system. Changes apply immediately.
- **Version** is at the top right in the menu row. When a newer one is out, a button next to it downloads and replaces the program. The deb and rpm packages are updated by hand from the release page.
- **Icon:** on Linux the portable version adds a shortcut to the application menu when it starts. Without it the window has no icon on Wayland.
- **Path preview** shows where and in what order the tool will go.

## Command line

The command line tool speaks only Czech.

```bash
# computes the path and saves a preview, sends nothing to the plotter
cargo run --release -p jadro -- drawing.svg --nahled preview.svg

# sends to the plotter, asks before cutting
cargo run --release -p jadro -- drawing.svg --odeslat --sila 150
```

### Knife test

```bash
cargo run --release -p jadro -- --zkouska --odeslat
```

Cuts 16 squares of 10 × 10 mm. A 100 × 100 mm paper with its corner at the origin of the mat is enough.

| Row from the top | Force | Blade offset from left to right (mm) |
|---|---|---|
| 1 | 150 | 0.20 · 0.25 · 0.30 · 0.35 |
| 2 | 150 | 0.40 · 0.45 · 0.50 · 0.55 |
| 3 | 180 | 0.20 · 0.25 · 0.30 · 0.35 |
| 4 | 180 | 0.40 · 0.45 · 0.50 · 0.55 |

Enter the value of the square with the sharpest corners into the material in the window.

### Scoring test

```bash
cargo run --release -p jadro -- --zkouska-ryhy --odeslat
```

Cuts 8 small cards with a score in the middle. The force from top to bottom is 180, 220, 260 and 300, with one pass on the left and two on the right. If 300 is not enough, `--zkouska-silne-ryhy` does the same with forces 300, 340, 380 and 430. Enter the values of the card that folds best into the material in the window.

### Bluetooth test

```bash
cargo run --release -p jadro -- --zkouska-bt
```

Scores and cuts two small cards on a 100 × 100 mm paper, the left one at speed 20 and the right one at 200. Then it scores dense lines and stops by itself after 5 s. The `--bluetooth` option sends an ordinary drawing over Bluetooth.

## Tests

`cargo test --workspace` checks dimensions, the path on a simulated knife, projects and sending to a simulated plotter. No plotter is needed.

## Translating into another language

Czech texts are directly in the code in the `t!("…")` macro, English is in `jazyky/en.json`. To add a language:

1. Copy `jazyky/en.json` to, say, `jazyky/de.json` and translate the right-hand side. `{0}` and `{1}` must stay, only their order may change.
2. Add a row with the language to `JAZYKY` in `jadro/src/jazyk.rs`.

A text missing in the new language is shown in English. `cargo test` checks that English is complete and that no number in braces is missing.

## Releasing a new version

A release is started by pushing a tag such as `v0.2.0` to GitHub. The version in `Cargo.toml` does not need changing, the workflow takes it from the tag. It builds the program for Windows and Linux, tries the packages on six distributions and only then creates the release. The same can be started by hand without a release: Actions → Build → Run workflow.

## Acknowledgements

The description of the Bluetooth communication is based on the [Knutcut](https://github.com/knutwurst/knutcut) project. No code was taken from it.

## License

[PolyForm Noncommercial License 1.0.0](LICENSE)

---

<a name="cs"></a>

<p align="center"><img src="ikony/vlajky/cz.svg" height="14" alt="CZ"> <b>Čeština</b> · <img src="ikony/vlajky/gb.svg" height="14" alt="GB"> <a href="#en">English</a></p>

Program pro řezací plotr VEVOR Smart3, náhrada ExactCutu. Kresbu připravíš v Inkscapu, barva čáry určí, co se s ní stane:

| Barva | Operace | Držák |
|---|---|---|
| červená | řez | pravý, nůž |
| modrá | rýha | levý, rýhovací hrot |
| zelená | tužka | levý, tužka nebo pero |

Barvy jde v programu přiřadit i jinak. Co program má umět, je v [ZADANI.md](ZADANI.md), komunikace s plotrem v [PROTOCOL.md](PROTOCOL.md).

Hotové je okno s podložkou, import SVG a obrázků, tvary, text, materiály, náhled dráhy a odeslání do plotru přes USB nebo Bluetooth. V Linuxu je obojí vyzkoušené na plotru, ve Windows zatím jen na napodobenině.

## Stažení

Hotové soubory jsou v [Releases](https://github.com/DaTTcz/Penknife/releases/latest).

| Soubor | Pro koho | Aktualizace |
|---|---|---|
| `.exe`, `.zip` | Windows, program bez instalace | sama se stáhne a vymění |
| `.AppImage`, `.tar.gz` | jakýkoli Linux, bez instalace | sama se stáhne a vymění |
| `.deb`, `.rpm` | Debian, Ubuntu, Mint, Fedora, openSUSE | nový balíček ze stránky vydání |

Přenosnou verzi stačí spustit, v Linuxu jí předtím povol spouštění (`chmod +x`).

## Spuštění ze zdrojových kódů

Je potřeba stabilní [Rust](https://rustup.rs) 1.95 nebo novější, v Linuxu i balíčky `build-essential`, `libwayland-dev` a `libxkbcommon-dev`.

```bash
cargo run --release
```

## Práva k USB v Linuxu

Přes USB bez `sudo` k plotru pustí `sudo usermod -aG lp $USER` a nové přihlášení, příkaz ke zkopírování nabídne i okno Plotr. Balíčky deb a rpm to při instalaci zařídí samy. Přes Bluetooth žádná práva nastavovat nemusíš.

## Ovládání

- **Okno:** nahoře je nabídka Soubor, Plotr, Nastavení a Nápověda a pod ní Zpět, Dopředu a další úpravy. Vlevo jsou ikony Import, Tvary, Text, Pero a Spirograf. Vpravo dole zůstávají tlačítka Uložit HPGL a Odeslat do plotru.
- **Import** kresby SVG nebo obrázku tlačítkem, přes Ctrl+I, nebo přetažením souboru na podložku (na Waylandu přetažení nemusí fungovat).
- **Tvary** nabízí 50 tvarů s náhledy, od obdélníku po karetní znaky, bubliny a stuhy. Zaoblení, počet stran, cípů nebo zubů se mění vpravo.
- **Moje tvary** jsou ve stejné nabídce dole. Přidávají se ze SVG, nebo z podložky tlačítkem Přidat do mých tvarů. Leží vedle nastavení programu (`tvary.json`), takže je aktualizace nesmaže.
- **Text** se píše vpravo, písmo se vybírá z nainstalovaných. Překryté znaky se spojí do jednoho obrysu.
- **Pero** (P) kreslí rovné čáry klikáním. Spojením s prvním bodem vznikne uzavřený tvar. Vpravo se zvolí, jestli je čára řez, rýha nebo tužka, takže jde tvar rozříznout nebo orýhovat. Body se dají později posouvat.
- **Spirograf** kreslí obrazce z ozubených koleček. Nastaví se zuby prstence, zuby kolečka, poloha dírky a jestli kolečko obíhá uvnitř nebo vně, případně se vybere předvolba nebo Náhodně. Je určený hlavně pro tužku a po vložení jde dál upravovat.
- **Obrázek** (PNG, JPG, WebP, BMP, GIF) se vyřízne podle obrysu tmavé, světlé nebo neprůhledné části. Vpravo se nastaví citlivost, vyhlazení a odstup řezu od okraje.
- Tvary, texty i obrázky se ukládají do projektu tak, aby šly po otevření dál upravovat.
- **Myš:** klik vybere, tažení posune, rohy mění velikost, kolečko nahoře otáčí. Shift přidává do výběru, při posouvání drží rovný směr a při otáčení skáče po 15°.
- **Mřížka:** se stisknutým Ctrl se kreslení perem, body i posouvané objekty (levý horní roh) přichytí k mřížce. Dole ve stavovém řádku se nastaví rozteč hlavních a vedlejších čar. Vedlejší se při oddálení skryjí, Ctrl ale přichytává i k nim.
- **Rozmnožit** udělá z výběru víc stejných kusů ve zvoleném počtu sloupců a řad.
- **Uspořádat** přeskládá objekty na podložku co nejtěsněji podle jejich obrysu. **Vyplnit podložku** namnoží vybrané, kolikrát se vejde. Nastaví se mezera, odstup od okraje a otáčení. Co leží uvnitř jiného objektu nebo ho protíná čarou, třeba ohyb nebo výřez, zůstane s ním.
- **Víc podložek:** pruh nad podložkou je přepíná (i Ctrl+PageUp a Ctrl+PageDown), přidává a maže a přesouvá mezi nimi výběr. Při uspořádání jde na další podložky i to, co se nevejde. Do plotru a do HPGL jde vždy jen ta zobrazená. Každá podložka má svůj materiál, nová převezme ten zobrazené.
- **Pohled:** kolečko myši přibližuje, tažení pravým tlačítkem posouvá.
- **Typ jednotlivých čar:** vyber objekt, klikni na jeho čáru (další se Shiftem) a vpravo zvol řez, rýhu nebo tužku. Třeba tři strany se vyříznou a čtvrtá se orýhuje. Delete smaže jen označenou čáru, zbytek objektu zůstane.
- **Rozložit na čáry** udělá z každé strany objektu samostatnou čáru, kterou jde posunout, otočit nebo smazat. **Spojit čáry** vybrané čáry zase spojí tam, kde se dotýkají konci.
- **Společný obrys:** vyber víc překrytých objektů a vpravo zvol Sjednotit, Odečíst (od největšího ostatní) nebo Průnik. Výsledek jde kdykoli rozdělit na původní objekty.
- **Zrcadlit** jde vodorovně i svisle, jeden objekt nebo celý výběr. Hodí se na nažehlovací fólie.
- **Klávesy:** Ctrl+D duplikuje, H a V zrcadlí, Ctrl+Z vrací zpět, Ctrl+Y nebo Ctrl+Shift+Z dopředu, šipky posouvají o 1 mm (se Shiftem o 10 mm), Delete maže.
- **Plotr** v horní nabídce ukáže plotry na USB (objeví se samy) a po stisku Hledat i ty s Bluetooth. Tady se plotr připojí a odpojí. Program si pamatuje, který byl poslední, a připojí ho i tlačítko nad Uložit HPGL, kde je pořád vidět stav spojení.
- **Odeslat do plotru** použije připojený plotr, jinak nejdřív připojí ten poslední. Řezat začne až po potvrzení a spojení po úloze zůstane.
- **Moje materiály** v pravém panelu: tady se přidávají, upravují a mažou vlastní materiály se silou, rychlostí a posunem nože.
- **Nastavení** v horní nabídce: světlý nebo tmavý vzhled a jazyk (čeština, angličtina), obojí jde převzít ze systému. Změna platí hned.
- **Verze** je vpravo nahoře v řádku s menu. Když vyjde novější, objeví se vedle ní tlačítko, které ji stáhne a vymění. Balíčky deb a rpm se aktualizují ručně ze stránky vydání.
- **Ikonka:** v Linuxu si přenosná verze při startu zapíše zástupce do nabídky programů, na Waylandu bez něj okno ikonku nemá.
- **Náhled** ukáže, kudy a v jakém pořadí nástroj pojede.

## Příkazová řádka

```bash
# spočítá dráhu a uloží náhled, plotru nic nepošle
cargo run --release -p jadro -- kresba.svg --nahled nahled.svg

# pošle do plotru, před řezem se zeptá
cargo run --release -p jadro -- kresba.svg --odeslat --sila 150
```

### Zkouška nože

```bash
cargo run --release -p jadro -- --zkouska --odeslat
```

Vyřízne 16 čtverců 10 × 10 mm, stačí papír 100 × 100 mm s rohem v počátku podložky.

| Řada shora | Síla | Posun ostří zleva doprava (mm) |
|---|---|---|
| 1. | 150 | 0,20 · 0,25 · 0,30 · 0,35 |
| 2. | 150 | 0,40 · 0,45 · 0,50 · 0,55 |
| 3. | 180 | 0,20 · 0,25 · 0,30 · 0,35 |
| 4. | 180 | 0,40 · 0,45 · 0,50 · 0,55 |

Hodnotu od čtverce s nejostřejšími rohy zapiš v okně do materiálu.

### Zkouška rýhy

```bash
cargo run --release -p jadro -- --zkouska-ryhy --odeslat
```

Vyřízne 8 kartiček s rýhou uprostřed. Síla je shora dolů 180, 220, 260 a 300, vlevo jeden průchod, vpravo dva. Když 300 nestačí, `--zkouska-silne-ryhy` udělá totéž se silami 300, 340, 380 a 430. Hodnoty od kartičky, která se ohýbá nejlépe, zapiš v okně do materiálu.

### Zkouška Bluetooth

```bash
cargo run --release -p jadro -- --zkouska-bt
```

Na papír 100 × 100 mm orýhuje a vyřízne dvě kartičky, levou rychlostí 20 a pravou 200. Potom rýhuje husté čáry a po 5 s se sama zastaví. Běžnou kresbu pošle přes Bluetooth volba `--bluetooth`.

## Testy

`cargo test --workspace` ověří rozměry, dráhu na simulovaném noži, projekt a odesílání proti napodobenině plotru. Plotr k tomu není potřeba.

## Překlad do dalšího jazyka

České texty jsou přímo v kódu v makru `t!("…")`, angličtina je v `jazyky/en.json`. Další jazyk:

1. Zkopíruj `jazyky/en.json` třeba na `jazyky/de.json` a přelož pravou stranu. `{0}`, `{1}` zůstávají, jen můžou změnit pořadí.
2. Přidej řádek s jazykem do `JAZYKY` v `jadro/src/jazyk.rs`.

Text, který v novém jazyku chybí, se ukáže anglicky. `cargo test` hlídá, že angličtina je úplná a že nikde nechybí číslo v závorkách.

## Vydání nové verze

Vydání spouští tag ve tvaru `v0.2.0` pushnutý na GitHub. Verzi v `Cargo.toml` měnit nemusíš, workflow si ji vezme z tagu. Sestaví program pro Windows i Linux, vyzkouší balíčky na šesti distribucích a teprve pak vytvoří vydání. Bez vydání jde totéž spustit ručně: Actions → Build → Run workflow.

## Poděkování

Popis komunikace přes Bluetooth vychází z projektu [Knutcut](https://github.com/knutwurst/knutcut). Kód z něj převzatý není.

## Licence

[PolyForm Noncommercial License 1.0.0](LICENSE)
