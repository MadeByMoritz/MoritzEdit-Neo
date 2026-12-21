# MoritzEdit Neo

Ein Code-Editor für Linux im Aufbau von VS Code – komplett in Rust, mit
dem Orbit Kit von PinkStarOS gezeichnet, in den Moritz-Schriften und den
Farben von PinkStarOS. Die Zwei-Ordner-Ansicht des alten MoritzEdit (mzed)
mit ihren Tasten ist eingebaut.

![Editor](docs/editor.png)

| | |
|---|---|
| ![Befehlspalette](docs/befehlspalette.png) | ![Zwei-Ordner-Ansicht](docs/zwei-ordner.png) |

## Was drin ist

- **Workbench wie VS Code:** Aktivitätsleiste, Seitenleiste (Explorer mit
  geöffneten Editoren, Gliederung und Zeitachse; Suche; Quellcodeverwaltung;
  Ausführen und Debuggen), Editorgruppen mit Reitern, Vorschau-Reitern,
  Anheften und Teilen, Navigationspfad, Panel (Probleme, Ausgabe,
  Debugkonsole, Terminal), Statusleiste, Menüleiste, Zen-Modus, Vollbild.
- **Editor:** Mehrfach-Cursor (Alt+Klick, Strg+D, Strg+Umschalt+L,
  Spaltenauswahl), Suchen und Ersetzen mit Regex, Groß-/Kleinschreibung,
  ganzen Wörtern und Erhalt der Schreibweise, Faltung, Zeilenumbruch,
  Minimap, fixierter Bildlauf, Einrückungslinien, Klammerpaar-Farben,
  Leerraum-Anzeige, Lineale, automatische Klammern und Einrückung,
  Kommentare, Zeilen verschieben/kopieren, Groß-/Kleinschreibung,
  Sortieren, Snippets, Emmet-Kurzformen, Kodierungen und Zeilenenden.
- **Über 100 Sprachen** werden erkannt (Endung, Dateiname, Shebang) und
  mit TextMate-Grammatiken in den PinkStar-Farben eingefärbt – Python,
  Rust, C/C++, JavaScript/TypeScript, Go, Java, Shell, Markdown, …
  Neue Dateien und Dateien ohne Endung bekommen ihre Sprache beim Tippen
  aus dem Inhalt (`workbench.editor.languageDetection`).
- **Sprachserver (LSP):** installierte Server (pylsp, pyright,
  rust-analyzer, clangd, gopls, typescript-language-server …) starten von
  selbst: Vervollständigung, Hinweise, Parameterhilfe, Gehe zu
  Definition/Verweisen, Umbenennen, Formatieren, Codeaktionen, Diagnosen.
- **Debuggen (DAP):** debugpy für Python, lldb-dap oder gdb für C, C++ und
  Rust; Haltepunkte (auch bedingt), Variablen, Aufrufliste, Debugkonsole,
  Werte im Editor. `launch.json` wie bei VS Code.
- **Aufgaben:** `tasks.json` plus erkannte Aufgaben aus Makefile, Cargo,
  npm, Go, Meson, CMake, pytest; „Aktive Datei ausführen“ für über 40
  Sprachen; Compilerfehler landen in „Probleme“.
- **Git** über das `git`-Programm: Status, Bereitstellen, Commit, Amend,
  Branches, Pull/Push/Sync/Fetch, Stash, Änderungsmarken im Editor,
  Vergleichsansicht, Verlauf, Blame, Zeitachse.
- **Integriertes Terminal: Komet**, das Terminal von PinkStarOS, mit
  seinem Prompt (`benutzer:~$` in den Farben von PinkStarOS), seiner
  Schrift, seinen Farben und seinem Verlauf aus
  `~/.config/pinkstaros/komet.toml`. Die Shell läuft wie in Komet unter
  dem Namen `komet`, daher bleiben Prompt und `ls`-Farben auch nach
  `su -` oder `su moritz` so wie in Komet (mit dem `su`-Hook von Orbit,
  `komet-su.bash`).
- **Scrollen wie auf dem Desktop:** Richtung und Tempo von Mausrad und
  Touchpad kommen aus den Orbit-Einstellungen, ein Radschritt gleitet wie
  in allen Orbit-Programmen.
- **Tastenbelegung wie VS Code oder wie mzed** (`moritzedit.keymap`, auch
  auf der Willkommensseite): mit mzed speichert Strg+O unter, Strg+X
  schließt, Strg+K schneidet Zeilen aus und sammelt sie, Strg+U fügt ein,
  Strg+W sucht, Strg+A beginnt eine Auswahl mit den Pfeiltasten, Strg+L
  springt zu einer Zeile, Strg+R fügt eine Datei ein.
- **Explorer:** ein Klick wählt aus, ein Doppelklick öffnet
  (`workbench.list.openMode`); die Markierung folgt dem aktiven Editor.
- **Einstellungen** als grafischer Editor und als `settings.json` im
  Format von VS Code, inklusive `.vscode/settings.json` und Sprachblöcken
  wie `"[python]"`; **Tastenkombinationen** mit Akkorden (Strg+K Strg+S),
  grafisch änderbar und als `keybindings.json`.
- **Zwei-Ordner-Ansicht** (Strg+Alt+M): Tab, Leertaste, Strg+K kopieren,
  Strg+V verschieben, Strg+D löschen, Strg+U umbenennen, Strg+N/Strg+F neu,
  Strg+W suchen, Strg+L Pfad, Strg+B Rechte, Strg+Y Größe, Strg+A
  versteckte Dateien, Strg+S Sortierung, Strg+O andere Seite, Strg+T
  Terminal – wie in mzed.
- Markdown-Vorschau in Moritz Rhythm, Bildbetrachter, Willkommensseite,
  Schnellöffnen mit unscharfer Suche, Befehlspalette, Wiederherstellen
  ungespeicherter Dateien nach dem Beenden.
- **Deutsch und Englisch**, beim ersten Start gewählt, jederzeit mit Alt+L.

Nicht enthalten sind ein Erweiterungs-Marketplace, Copilot und andere
KI-Dienste.

## Installieren

Auf PinkStarOS und Debian 13 (amd64) mit
[PinkPkg](https://github.com/MadeByMoritz/PinkPkg):

```sh
sudo pinkpkg update
sudo pinkpkg install moritzedit-neo
```

Ohne PinkPkg: das `.deb` aus dem
[neuesten Release](https://github.com/MadeByMoritz/MoritzEdit-Neo/releases/latest)
laden und mit `sudo apt install ./moritzedit-neo_*_amd64.deb` installieren.
Das Archiv (`.tar.gz`) im selben Release installiert ohne Root nach `~/.local`.

Starten: `mzneo [Ordner oder Dateien]`, `mzneo --dual` startet mit der
Zwei-Ordner-Ansicht, `mzneo --help` zeigt alle Optionen.

## Selbst bauen

Voraussetzungen: Rust (rustup), ein C-Linker und die Wayland-Bibliotheken:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev
./install.sh                 # nach ~/.local
PREFIX=/usr/local sudo -E ./install.sh   # systemweit
```

Die Dateien eines Release (`.deb`, Archiv, `SHA256SUMS`) baut
`packaging/build.sh` nach `dist/`.

## Aufbau

| Verzeichnis | Inhalt |
|---|---|
| `crates/neo` | der Editor (`mzneo`) |
| `crates/orbit-kit` | Widget-Kit von PinkStarOS (Kopie, eigenständig) |
| `crates/orbit-i18n` | Übersetzungen Deutsch/Englisch |
| `crates/orbit-term` | Terminal-Kern von Orbit |
| `crates/komet` | Komet: Terminal-Ansicht, Schrift, Einstellungen und Prompt |
| `assets/fonts` | Moritz Beat, Code, Rhythm und Pulse |

Fremde Crates werden beim Bauen von crates.io geladen und liegen nicht im
Repository; siehe [THIRD-PARTY.md](THIRD-PARTY.md). Die frühere
Spezifikation steht in [docs/SPEZIFIKATION.md](docs/SPEZIFIKATION.md).

## Lizenz

Moritz Open License (MOL) 1.0, siehe [LICENSE.md](LICENSE.md).
