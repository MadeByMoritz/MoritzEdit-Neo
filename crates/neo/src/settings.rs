// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Settings in the format of VS Code: `settings.json` of the user (JSON
//! with comments), overridden by `.vscode/settings.json` of the open
//! folder. Every known setting has a default, a description and a
//! category for the settings editor.

use std::path::{Path, PathBuf};

use orbit_i18n::mark;
use serde_json::{Map, Value};

/// What kind of value a setting takes, for the settings editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Number,
    Text,
    Choice(&'static [&'static str]),
    /// Lists and objects, edited in `settings.json`.
    Json,
}

#[derive(Debug, Clone, Copy)]
pub struct Def {
    pub key: &'static str,
    /// Default as JSON text.
    pub default: &'static str,
    pub kind: Kind,
    /// German description, translated where shown.
    pub desc: &'static str,
}

macro_rules! def {
    ($key:expr, $default:expr, $kind:expr, $desc:expr) => {
        Def {
            key: $key,
            default: $default,
            kind: $kind,
            desc: $desc,
        }
    };
}

use Kind::*;

pub static DEFS: &[Def] = &[
    // Editor
    def!("editor.fontSize", "14", Number, mark("Schriftgröße im Editor in Pixeln.")),
    def!("editor.fontWeight", "\"normal\"", Choice(&["normal", "medium", "bold"]), mark("Schriftstärke im Editor (Moritz Code).")),
    def!("editor.lineHeight", "0", Number, mark("Zeilenhöhe; 0 berechnet sie aus der Schriftgröße.")),
    def!("editor.letterSpacing", "0", Number, mark("Zusätzlicher Zeichenabstand in Pixeln.")),
    def!("editor.tabSize", "4", Number, mark("Anzahl Leerzeichen pro Tabulator.")),
    def!("editor.insertSpaces", "true", Bool, mark("Beim Drücken von Tab Leerzeichen einfügen.")),
    def!("editor.detectIndentation", "true", Bool, mark("Einrückung aus dem Dateiinhalt erkennen.")),
    def!("editor.wordWrap", "\"off\"", Choice(&["off", "on", "wordWrapColumn", "bounded"]), mark("Wie lange Zeilen umbrochen werden.")),
    def!("editor.wordWrapColumn", "80", Number, mark("Umbruchspalte für wordWrapColumn und bounded.")),
    def!("editor.lineNumbers", "\"on\"", Choice(&["on", "off", "relative", "interval"]), mark("Anzeige der Zeilennummern.")),
    def!("editor.minimap.enabled", "true", Bool, mark("Minimap anzeigen.")),
    def!("editor.minimap.side", "\"right\"", Choice(&["right", "left"]), mark("Seite der Minimap.")),
    def!("editor.minimap.renderCharacters", "true", Bool, mark("Zeichen in der Minimap darstellen statt Blöcken.")),
    def!("editor.minimap.maxColumn", "120", Number, mark("Breite der Minimap in Zeichen.")),
    def!("editor.renderWhitespace", "\"selection\"", Choice(&["none", "boundary", "selection", "trailing", "all"]), mark("Darstellung von Leerraum.")),
    def!("editor.renderControlCharacters", "true", Bool, mark("Steuerzeichen darstellen.")),
    def!("editor.rulers", "[]", Json, mark("Senkrechte Linien nach bestimmten Spalten.")),
    def!("editor.cursorStyle", "\"line\"", Choice(&["line", "block", "underline", "line-thin", "block-outline", "underline-thin"]), mark("Form des Cursors.")),
    def!("editor.cursorBlinking", "\"blink\"", Choice(&["blink", "smooth", "phase", "expand", "solid"]), mark("Blinkverhalten des Cursors.")),
    def!("editor.cursorWidth", "2", Number, mark("Breite des Strich-Cursors in Pixeln.")),
    def!("editor.cursorSurroundingLines", "0", Number, mark("Sichtbare Zeilen um den Cursor beim Rollen.")),
    def!("editor.smoothScrolling", "false", Bool, mark("Weiches Rollen im Editor.")),
    def!("editor.mouseWheelZoom", "false", Bool, mark("Mit Strg und Mausrad die Schrift vergrößern.")),
    def!("editor.scrollBeyondLastLine", "true", Bool, mark("Über die letzte Zeile hinaus rollen.")),
    def!("editor.autoClosingBrackets", "\"languageDefined\"", Choice(&["always", "languageDefined", "beforeWhitespace", "never"]), mark("Klammern automatisch schließen.")),
    def!("editor.autoClosingQuotes", "\"languageDefined\"", Choice(&["always", "languageDefined", "beforeWhitespace", "never"]), mark("Anführungszeichen automatisch schließen.")),
    def!("editor.autoSurround", "\"languageDefined\"", Choice(&["languageDefined", "quotes", "brackets", "never"]), mark("Auswahl beim Tippen einer Klammer umschließen.")),
    def!("editor.autoIndent", "\"full\"", Choice(&["none", "keep", "brackets", "advanced", "full"]), mark("Automatische Einrückung.")),
    def!("editor.formatOnSave", "false", Bool, mark("Beim Speichern formatieren.")),
    def!("editor.formatOnPaste", "false", Bool, mark("Beim Einfügen formatieren.")),
    def!("editor.formatOnType", "false", Bool, mark("Beim Tippen formatieren.")),
    def!("editor.bracketPairColorization.enabled", "true", Bool, mark("Klammerpaare einfärben.")),
    def!("editor.guides.indentation", "true", Bool, mark("Einrückungslinien anzeigen.")),
    def!("editor.guides.bracketPairs", "false", Bool, mark("Linien zwischen Klammerpaaren anzeigen.")),
    def!("editor.renderLineHighlight", "\"line\"", Choice(&["none", "gutter", "line", "all"]), mark("Hervorhebung der aktuellen Zeile.")),
    def!("editor.folding", "true", Bool, mark("Code-Faltung aktivieren.")),
    def!("editor.showFoldingControls", "\"mouseover\"", Choice(&["always", "never", "mouseover"]), mark("Wann die Faltpfeile sichtbar sind.")),
    def!("editor.glyphMargin", "true", Bool, mark("Randspalte für Haltepunkte anzeigen.")),
    def!("editor.stickyScroll.enabled", "true", Bool, mark("Umgebende Blöcke beim Rollen oben festhalten.")),
    def!("editor.quickSuggestions", "true", Bool, mark("Vorschläge beim Tippen anzeigen.")),
    def!("editor.quickSuggestionsDelay", "10", Number, mark("Verzögerung der Vorschläge in Millisekunden.")),
    def!("editor.suggestOnTriggerCharacters", "true", Bool, mark("Vorschläge nach Auslösezeichen wie dem Punkt.")),
    def!("editor.acceptSuggestionOnEnter", "\"on\"", Choice(&["on", "smart", "off"]), mark("Vorschlag mit Enter übernehmen.")),
    def!("editor.wordBasedSuggestions", "\"matchingDocuments\"", Choice(&["off", "currentDocument", "matchingDocuments", "allDocuments"]), mark("Wörter aus Dokumenten vorschlagen.")),
    def!("editor.snippetSuggestions", "\"inline\"", Choice(&["top", "bottom", "inline", "none"]), mark("Platz der Snippets in den Vorschlägen.")),
    def!("editor.parameterHints.enabled", "true", Bool, mark("Parameterhilfe anzeigen.")),
    def!("editor.hover.enabled", "true", Bool, mark("Hinweise beim Überfahren anzeigen.")),
    def!("editor.hover.delay", "300", Number, mark("Verzögerung der Hinweise in Millisekunden.")),
    def!("editor.occurrencesHighlight", "true", Bool, mark("Vorkommen des Worts unter dem Cursor hervorheben.")),
    def!("editor.selectionHighlight", "true", Bool, mark("Gleiche Stellen wie die Auswahl hervorheben.")),
    def!("editor.links", "true", Bool, mark("Links erkennen und mit Strg+Klick öffnen.")),
    def!("editor.matchBrackets", "\"always\"", Choice(&["always", "near", "never"]), mark("Passende Klammern hervorheben.")),
    def!("editor.multiCursorModifier", "\"alt\"", Choice(&["alt", "ctrlCmd"]), mark("Taste für weitere Cursor per Mausklick.")),
    def!("editor.find.seedSearchStringFromSelection", "\"always\"", Choice(&["never", "always", "selection"]), mark("Suche mit der Auswahl vorbelegen.")),
    def!("editor.find.autoFindInSelection", "\"never\"", Choice(&["never", "always", "multiline"]), mark("Automatisch in der Auswahl suchen.")),
    def!("editor.emptySelectionClipboard", "true", Bool, mark("Ohne Auswahl die ganze Zeile kopieren.")),
    def!("editor.dragAndDrop", "true", Bool, mark("Auswahl per Ziehen verschieben.")),
    def!("editor.codeLens", "true", Bool, mark("CodeLens anzeigen.")),
    def!("editor.lightbulb.enabled", "\"on\"", Choice(&["on", "off"]), mark("Glühbirne für Codeaktionen.")),
    def!("editor.inlayHints.enabled", "\"on\"", Choice(&["on", "off", "onUnlessPressed", "offUnlessPressed"]), mark("Inlay-Hinweise anzeigen.")),
    def!("editor.trimAutoWhitespace", "true", Bool, mark("Automatisch eingefügten Leerraum am Zeilenende entfernen.")),
    def!("editor.semanticHighlighting.enabled", "\"configuredByTheme\"", Choice(&["true", "false", "configuredByTheme"]), mark("Semantische Hervorhebung.")),
    def!("editor.padding.top", "0", Number, mark("Abstand über der ersten Zeile.")),
    def!("editor.unicodeHighlight.ambiguousCharacters", "true", Bool, mark("Verwechselbare Unicode-Zeichen hervorheben.")),
    def!("editor.accessibilitySupport", "\"auto\"", Choice(&["auto", "on", "off"]), mark("Unterstützung für Bildschirmleser.")),
    // Files
    def!("files.autoSave", "\"off\"", Choice(&["off", "afterDelay", "onFocusChange", "onWindowChange"]), mark("Automatisches Speichern.")),
    def!("files.autoSaveDelay", "1000", Number, mark("Verzögerung für afterDelay in Millisekunden.")),
    def!("files.encoding", "\"utf8\"", Choice(&["utf8", "utf8bom", "utf16le", "utf16be", "windows1252", "iso88591", "iso885915"]), mark("Standard-Zeichenkodierung neuer Dateien.")),
    def!("files.autoGuessEncoding", "true", Bool, mark("Kodierung beim Öffnen erraten.")),
    def!("files.eol", "\"auto\"", Choice(&["auto", "\n", "\r\n"]), mark("Standard-Zeilenende.")),
    def!("files.trimTrailingWhitespace", "false", Bool, mark("Leerraum am Zeilenende beim Speichern entfernen.")),
    def!("files.insertFinalNewline", "false", Bool, mark("Beim Speichern einen Zeilenumbruch am Ende einfügen.")),
    def!("files.trimFinalNewlines", "false", Bool, mark("Leere Zeilen am Dateiende beim Speichern entfernen.")),
    def!("files.exclude", "{\"**/.git\": true, \"**/.svn\": true, \"**/.hg\": true, \"**/CVS\": true, \"**/.DS_Store\": true, \"**/Thumbs.db\": true}", Json, mark("Glob-Muster für Dateien, die der Explorer ausblendet.")),
    def!("files.watcherExclude", "{\"**/.git/objects/**\": true, \"**/node_modules/**\": true, \"**/target/**\": true}", Json, mark("Vom Dateiwächter ausgenommene Pfade.")),
    def!("files.associations", "{}", Json, mark("Dateimuster einer Sprache zuordnen, zum Beispiel \"*.conf\": \"ini\".")),
    def!("files.hotExit", "\"onExitAndWindowClose\"", Choice(&["off", "onExit", "onExitAndWindowClose"]), mark("Ungespeicherte Änderungen beim Beenden merken.")),
    def!("files.enableTrash", "true", Bool, mark("Gelöschte Dateien in den Papierkorb verschieben.")),
    def!("files.defaultLanguage", "\"\"", Text, mark("Sprache neuer unbenannter Dateien.")),
    def!("files.simpleDialog.enable", "true", Bool, mark("Eingebauten Dateidialog verwenden.")),
    // Explorer
    def!("explorer.confirmDelete", "true", Bool, mark("Vor dem Löschen nachfragen.")),
    def!("explorer.confirmDragAndDrop", "true", Bool, mark("Vor dem Verschieben per Ziehen nachfragen.")),
    def!("explorer.compactFolders", "true", Bool, mark("Einzelne verschachtelte Ordner in einer Zeile zeigen.")),
    def!("explorer.sortOrder", "\"default\"", Choice(&["default", "mixed", "filesFirst", "type", "modified", "foldersNestsFiles"]), mark("Sortierung im Explorer.")),
    def!("explorer.autoReveal", "true", Bool, mark("Geöffnete Datei im Explorer zeigen.")),
    def!("moritzedit.keymap", "\"vscode\"", Choice(&["vscode", "mzed"]), mark("Tastenbelegung im Editor: wie VS Code oder wie mzed (Strg+O speichert unter, Strg+X schließt, Strg+K schneidet die Zeile aus, Strg+W sucht).")),
    def!("workbench.editor.languageDetection", "true", Bool, mark("Sprache neuer Dateien und von Dateien ohne Endung am Inhalt erkennen.")),
    def!("workbench.list.openMode", "\"doubleClick\"", Choice(&["doubleClick", "singleClick"]), mark("Dateien in Explorer und Listen mit Doppelklick oder schon mit einem Klick öffnen.")),
    def!("explorer.openEditors.visible", "false", Bool, mark("Abschnitt „Geöffnete Editoren“ anzeigen.")),
    def!("explorer.decorations.colors", "true", Bool, mark("Dateien nach Git-Zustand und Fehlern einfärben.")),
    def!("explorer.decorations.badges", "true", Bool, mark("Kennzeichen wie M oder U anzeigen.")),
    def!("explorer.excludeGitIgnore", "false", Bool, mark("Von .gitignore ausgeschlossene Dateien ausblenden.")),
    // Search
    def!("search.exclude", "{\"**/node_modules\": true, \"**/bower_components\": true, \"**/*.code-search\": true, \"**/target\": true}", Json, mark("Von der Suche ausgenommene Muster.")),
    def!("search.useIgnoreFiles", "true", Bool, mark(".gitignore und .ignore bei der Suche beachten.")),
    def!("search.followSymlinks", "true", Bool, mark("Symbolischen Verknüpfungen folgen.")),
    def!("search.smartCase", "false", Bool, mark("Groß-/Kleinschreibung beachten, wenn der Suchtext Großbuchstaben enthält.")),
    def!("search.maxResults", "20000", Number, mark("Höchstzahl der Suchtreffer.")),
    def!("search.showLineNumbers", "false", Bool, mark("Zeilennummern in den Suchergebnissen.")),
    def!("search.collapseResults", "\"alwaysExpand\"", Choice(&["auto", "alwaysCollapse", "alwaysExpand"]), mark("Ergebnisse eingeklappt zeigen.")),
    // Workbench
    def!("workbench.colorTheme", "\"PinkStar Dark\"", Choice(&["PinkStar Dark", "PinkStar Light", "PinkStar High Contrast"]), mark("Farbdesign.")),
    def!("workbench.startupEditor", "\"welcomePage\"", Choice(&["none", "welcomePage", "readme", "newUntitledFile"]), mark("Was beim Start ohne Datei geöffnet wird.")),
    def!("workbench.sideBar.location", "\"left\"", Choice(&["left", "right"]), mark("Seite der Seitenleiste.")),
    def!("workbench.activityBar.location", "\"default\"", Choice(&["default", "top", "bottom", "hidden"]), mark("Ort der Aktivitätsleiste.")),
    def!("workbench.statusBar.visible", "true", Bool, mark("Statusleiste anzeigen.")),
    def!("workbench.editor.showTabs", "\"multiple\"", Choice(&["multiple", "single", "none"]), mark("Reiter der Editoren.")),
    def!("workbench.editor.enablePreview", "true", Bool, mark("Einfach geöffnete Dateien als Vorschau in einem Reiter.")),
    def!("workbench.editor.enablePreviewFromQuickOpen", "false", Bool, mark("Dateien aus dem Schnellöffnen als Vorschau öffnen.")),
    def!("workbench.editor.highlightModifiedTabs", "false", Bool, mark("Geänderte Reiter oben markieren.")),
    def!("workbench.editor.tabSizing", "\"fit\"", Choice(&["fit", "shrink", "fixed"]), mark("Breite der Reiter.")),
    def!("workbench.editor.wrapTabs", "false", Bool, mark("Reiter in mehrere Zeilen umbrechen.")),
    def!("workbench.editor.closeOnFileDelete", "false", Bool, mark("Editor schließen, wenn die Datei gelöscht wurde.")),
    def!("workbench.editor.openPositioning", "\"right\"", Choice(&["left", "right", "first", "last"]), mark("Wo neue Reiter erscheinen.")),
    def!("workbench.editor.revealIfOpen", "false", Bool, mark("Bereits offene Editoren in anderen Gruppen zeigen statt neu öffnen.")),
    def!("workbench.editor.limit.enabled", "false", Bool, mark("Anzahl offener Editoren begrenzen.")),
    def!("workbench.editor.limit.value", "10", Number, mark("Höchstzahl offener Editoren.")),
    def!("workbench.tree.indent", "8", Number, mark("Einrückung in Bäumen in Pixeln.")),
    def!("workbench.tree.renderIndentGuides", "\"onHover\"", Choice(&["none", "onHover", "always"]), mark("Einrückungslinien in Bäumen.")),
    def!("workbench.panel.defaultLocation", "\"bottom\"", Choice(&["bottom", "left", "right"]), mark("Ort des Panels.")),
    def!("workbench.panel.opensMaximized", "\"preserve\"", Choice(&["always", "never", "preserve"]), mark("Panel maximiert öffnen.")),
    def!("workbench.view.alwaysShowHeaderActions", "false", Bool, mark("Aktionen in Ansichtsköpfen immer zeigen.")),
    def!("workbench.reduceMotion", "\"auto\"", Choice(&["on", "off", "auto"]), mark("Bewegungen reduzieren.")),
    def!("breadcrumbs.enabled", "true", Bool, mark("Navigationspfad über dem Editor.")),
    def!("breadcrumbs.symbolPath", "\"on\"", Choice(&["on", "off", "last"]), mark("Symbole im Navigationspfad.")),
    def!("outline.showVariables", "true", Bool, mark("Variablen in der Gliederung.")),
    // Window
    def!("window.zoomLevel", "0", Number, mark("Zoomstufe des Fensters.")),
    def!("window.menuBarVisibility", "\"classic\"", Choice(&["classic", "visible", "toggle", "hidden", "compact"]), mark("Sichtbarkeit der Menüleiste.")),
    def!("window.title", "\"${dirty}${activeEditorShort}${separator}${rootName}${separator}${appName}\"", Text, mark("Fenstertitel mit Platzhaltern.")),
    def!("window.restoreWindows", "\"all\"", Choice(&["preserve", "all", "folders", "one", "none"]), mark("Beim Start wiederherstellen.")),
    def!("window.confirmBeforeClose", "\"never\"", Choice(&["always", "keyboardOnly", "never"]), mark("Vor dem Schließen nachfragen.")),
    def!("window.openFoldersInNewWindow", "\"default\"", Choice(&["on", "off", "default"]), mark("Ordner in neuem Fenster öffnen.")),
    // Terminal
    def!("terminal.integrated.fontSize", "14", Number, mark("Schriftgröße im Terminal.")),
    def!("terminal.integrated.lineHeight", "1", Number, mark("Zeilenhöhe im Terminal als Faktor.")),
    def!("terminal.integrated.defaultProfile.linux", "\"\"", Text, mark("Standardshell; leer nimmt $SHELL.")),
    def!("terminal.integrated.cursorStyle", "\"block\"", Choice(&["block", "line", "underline"]), mark("Cursorform im Terminal.")),
    def!("terminal.integrated.cursorBlinking", "false", Bool, mark("Cursor im Terminal blinkt.")),
    def!("terminal.integrated.scrollback", "1000", Number, mark("Zeilen im Verlauf des Terminals.")),
    def!("terminal.integrated.cwd", "\"\"", Text, mark("Startordner neuer Terminals.")),
    def!("terminal.integrated.copyOnSelection", "false", Bool, mark("Auswahl im Terminal sofort kopieren.")),
    def!("terminal.integrated.rightClickBehavior", "\"default\"", Choice(&["default", "copyPaste", "paste", "selectWord", "nothing"]), mark("Rechtsklick im Terminal.")),
    def!("terminal.integrated.env.linux", "{}", Json, mark("Umgebungsvariablen für Terminals.")),
    def!("terminal.integrated.confirmOnExit", "\"never\"", Choice(&["never", "always", "hasChildProcesses"]), mark("Beim Beenden mit laufenden Terminals nachfragen.")),
    def!("terminal.integrated.enableBell", "false", Bool, mark("Glocke im Terminal.")),
    // Git
    def!("git.enabled", "true", Bool, mark("Git-Unterstützung.")),
    def!("git.path", "\"git\"", Text, mark("Pfad zum git-Programm.")),
    def!("git.autofetch", "false", Bool, mark("Regelmäßig von den Remotes abrufen.")),
    def!("git.autofetchPeriod", "180", Number, mark("Abstand des automatischen Abrufens in Sekunden.")),
    def!("git.confirmSync", "true", Bool, mark("Vor dem Synchronisieren nachfragen.")),
    def!("git.enableSmartCommit", "false", Bool, mark("Ohne bereitgestellte Änderungen alle Änderungen committen.")),
    def!("git.decorations.enabled", "true", Bool, mark("Git-Farben im Explorer.")),
    def!("git.openRepositoryInParentFolders", "\"always\"", Choice(&["always", "never", "prompt"]), mark("Repositorys in übergeordneten Ordnern öffnen.")),
    def!("git.inputValidation", "true", Bool, mark("Commit-Nachrichten prüfen.")),
    def!("git.postCommitCommand", "\"none\"", Choice(&["none", "push", "sync"]), mark("Nach dem Commit ausführen.")),
    def!("git.blame.editorDecoration.enabled", "false", Bool, mark("Git-Blame am Zeilenende.")),
    def!("scm.diffDecorations", "\"all\"", Choice(&["all", "gutter", "overview", "minimap", "none"]), mark("Änderungsmarken im Editor.")),
    def!("diffEditor.renderSideBySide", "true", Bool, mark("Vergleich nebeneinander statt untereinander.")),
    def!("diffEditor.ignoreTrimWhitespace", "true", Bool, mark("Leerraum am Anfang und Ende beim Vergleich ignorieren.")),
    def!("diffEditor.wordWrap", "\"inherit\"", Choice(&["off", "on", "inherit"]), mark("Zeilenumbruch im Vergleich.")),
    // Debug and tasks
    def!("debug.openDebug", "\"openOnDebugBreak\"", Choice(&["neverOpen", "openOnSessionStart", "openOnFirstSessionStart", "openOnDebugBreak"]), mark("Wann die Debug-Ansicht geöffnet wird.")),
    def!("debug.inlineValues", "\"auto\"", Choice(&["on", "off", "auto"]), mark("Variablenwerte im Editor beim Debuggen.")),
    def!("debug.toolBarLocation", "\"floating\"", Choice(&["floating", "docked", "hidden"]), mark("Ort der Debug-Werkzeugleiste.")),
    def!("debug.showBreakpointsInOverviewRuler", "false", Bool, mark("Haltepunkte in der Übersichtsleiste.")),
    def!("debug.console.fontSize", "14", Number, mark("Schriftgröße der Debugkonsole.")),
    def!("task.autoDetect", "\"on\"", Choice(&["on", "off"]), mark("Aufgaben aus Makefile, package.json und Cargo.toml erkennen.")),
    def!("task.quickOpen.history", "30", Number, mark("Zuletzt ausgeführte Aufgaben merken.")),
    // Languages
    def!("markdown.preview.fontSize", "16", Number, mark("Schriftgröße der Markdown-Vorschau (Moritz Rhythm).")),
    def!("markdown.preview.lineHeight", "1.6", Number, mark("Zeilenhöhe der Markdown-Vorschau.")),
    def!("markdown.preview.scrollEditorWithPreview", "true", Bool, mark("Editor mit der Vorschau rollen.")),
    def!("python.defaultInterpreterPath", "\"python3\"", Text, mark("Python-Interpreter für Ausführen und Debuggen.")),
    def!("python.terminal.activateEnvironment", "true", Bool, mark("Virtuelle Umgebung im Terminal aktivieren.")),
    // MoritzEdit
    def!("moritzedit.language", "\"de\"", Choice(&["de", "en"]), mark("Sprache der Oberfläche.")),
    def!("moritzedit.languageServers.enabled", "true", Bool, mark("Installierte Sprachserver (LSP) automatisch starten.")),
    def!("moritzedit.languageServers", "{}", Json, mark("Eigene Sprachserver je Sprache, zum Beispiel \"python\": [\"pyright-langserver\", \"--stdio\"].")),
    def!("moritzedit.dualPane.showHidden", "false", Bool, mark("Versteckte Dateien in der Zwei-Ordner-Ansicht.")),
    def!("moritzedit.dualPane.sort", "\"name\"", Choice(&["name", "size", "time", "ext"]), mark("Sortierung der Zwei-Ordner-Ansicht.")),
    def!("moritzedit.dualPane.openOnStartup", "false", Bool, mark("Mit der Zwei-Ordner-Ansicht starten.")),
    def!("moritzedit.uiScale", "1", Number, mark("Zusätzliche Skalierung der Oberfläche.")),
];

pub fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// German titles of the setting categories, by key prefix.
pub fn category(key: &str) -> &'static str {
    let first = key.split('.').next().unwrap_or("");
    match first {
        "editor" => mark("Texteditor"),
        "files" => mark("Dateien"),
        "explorer" => mark("Explorer"),
        "search" => mark("Suche"),
        "workbench" | "breadcrumbs" | "outline" => mark("Workbench"),
        "window" => mark("Fenster"),
        "terminal" => mark("Terminal"),
        "git" | "scm" | "diffEditor" => mark("Quellcodeverwaltung"),
        "debug" | "task" => mark("Debuggen und Aufgaben"),
        "markdown" | "python" => mark("Sprachen"),
        _ => mark("MoritzEdit"),
    }
}

/// Where configuration and state live.
pub struct Paths {
    pub config: PathBuf,
    pub state: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("moritzedit-neo");
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/state"))
            .join("moritzedit-neo");
        Self { config, state }
    }

    pub fn user_dir(&self) -> PathBuf {
        self.config.join("User")
    }

    pub fn settings(&self) -> PathBuf {
        self.user_dir().join("settings.json")
    }

    pub fn keybindings(&self) -> PathBuf {
        self.user_dir().join("keybindings.json")
    }

    pub fn snippets(&self) -> PathBuf {
        self.user_dir().join("snippets")
    }

    pub fn state_file(&self) -> PathBuf {
        self.state.join("state.json")
    }

    pub fn backups(&self) -> PathBuf {
        self.state.join("backups")
    }
}

impl Default for Paths {
    fn default() -> Self {
        Self::new()
    }
}

/// Strip `//` and `/* */` comments and trailing commas from JSONC.
pub fn strip_jsonc(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == ',' {
            // Drop a comma that only whitespace separates from } or ].
            let mut j = i + 1;
            while j < b.len() && b[j].is_whitespace() {
                j += 1;
            }
            if j < b.len() && (b[j] == '}' || b[j] == ']') {
                i += 1;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Parse JSON with comments into a value; errors give a message.
pub fn parse_jsonc(src: &str) -> Result<Value, String> {
    if src.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    serde_json::from_str(&strip_jsonc(src)).map_err(|e| e.to_string())
}

/// User settings merged with workspace settings.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub user: Map<String, Value>,
    pub workspace: Map<String, Value>,
    /// Language specific blocks like `"[python]": { ... }`.
    pub error: Option<String>,
}

impl Settings {
    pub fn load(paths: &Paths, folder: Option<&Path>) -> Settings {
        let mut s = Settings::default();
        match std::fs::read_to_string(paths.settings()) {
            Ok(text) => match parse_jsonc(&text) {
                Ok(Value::Object(m)) => s.user = m,
                Ok(_) => {}
                Err(e) => s.error = Some(e),
            },
            Err(_) => {}
        }
        if let Some(folder) = folder {
            s.load_workspace(folder);
        }
        s
    }

    pub fn load_workspace(&mut self, folder: &Path) {
        self.workspace.clear();
        if let Ok(text) = std::fs::read_to_string(folder.join(".vscode/settings.json")) {
            if let Ok(Value::Object(m)) = parse_jsonc(&text) {
                self.workspace = m;
            }
        }
    }

    /// The effective value: language block, workspace, user, default.
    pub fn get_for(&self, key: &str, lang: Option<&str>) -> Value {
        if let Some(lang) = lang {
            let block = format!("[{lang}]");
            for m in [&self.workspace, &self.user] {
                if let Some(v) = m.get(&block).and_then(|b| b.get(key)) {
                    return v.clone();
                }
            }
        }
        if let Some(v) = self.workspace.get(key) {
            return v.clone();
        }
        if let Some(v) = self.user.get(key) {
            return v.clone();
        }
        def(key)
            .and_then(|d| serde_json::from_str(d.default).ok())
            .unwrap_or(Value::Null)
    }

    pub fn get(&self, key: &str) -> Value {
        self.get_for(key, None)
    }

    pub fn bool(&self, key: &str) -> bool {
        match self.get(key) {
            Value::Bool(b) => b,
            Value::String(s) => s == "on" || s == "true",
            _ => false,
        }
    }

    pub fn bool_for(&self, key: &str, lang: &str) -> bool {
        match self.get_for(key, Some(lang)) {
            Value::Bool(b) => b,
            Value::String(s) => s == "on" || s == "true",
            _ => false,
        }
    }

    pub fn num(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or(0.0)
    }

    pub fn num_for(&self, key: &str, lang: &str) -> f64 {
        self.get_for(key, Some(lang)).as_f64().unwrap_or(0.0)
    }

    pub fn str(&self, key: &str) -> String {
        match self.get(key) {
            Value::String(s) => s,
            Value::Null => String::new(),
            v => v.to_string(),
        }
    }

    pub fn str_for(&self, key: &str, lang: &str) -> String {
        match self.get_for(key, Some(lang)) {
            Value::String(s) => s,
            Value::Null => String::new(),
            v => v.to_string(),
        }
    }

    pub fn is_modified(&self, key: &str) -> bool {
        self.user.contains_key(key)
    }

    /// Glob patterns that are switched on in an object setting.
    pub fn globs(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Value::Object(m) => m
                .into_iter()
                .filter(|(_, v)| v.as_bool().unwrap_or(false))
                .map(|(k, _)| k)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Change a user setting and write `settings.json` (comments in the
    /// file are not kept when it is rewritten this way).
    pub fn set_user(
        &mut self,
        paths: &Paths,
        key: &str,
        value: Option<Value>,
    ) -> std::io::Result<()> {
        match value {
            Some(v) => {
                self.user.insert(key.to_owned(), v);
            }
            None => {
                self.user.remove(key);
            }
        }
        self.save_user(paths)
    }

    pub fn save_user(&self, paths: &Paths) -> std::io::Result<()> {
        std::fs::create_dir_all(paths.user_dir())?;
        let text = serde_json::to_string_pretty(&Value::Object(self.user.clone()))
            .unwrap_or_else(|_| "{}".into());
        crate::text::buffer::write_atomic(&paths.settings(), format!("{text}\n").as_bytes())
    }

    /// Text of `settings.json` with every default, for "Default Settings".
    pub fn defaults_json() -> String {
        let mut out = String::from("{\n");
        let mut last_cat = "";
        for (i, d) in DEFS.iter().enumerate() {
            let cat = category(d.key);
            if cat != last_cat {
                out.push_str(&format!("\n  // {}\n", orbit_i18n::tr_text(cat)));
                last_cat = cat;
            }
            out.push_str(&format!("  // {}\n", orbit_i18n::tr_text(d.desc)));
            out.push_str(&format!("  \"{}\": {}", d.key, d.default));
            out.push_str(if i + 1 < DEFS.len() { ",\n" } else { "\n" });
        }
        out.push_str("}\n");
        out
    }
}

/// Remembered between runs: recent folders and files, the session.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    #[serde(default)]
    pub recent_folders: Vec<PathBuf>,
    #[serde(default)]
    pub recent_files: Vec<PathBuf>,
    #[serde(default)]
    pub language_chosen: bool,
    #[serde(default)]
    pub window_size: Option<(f32, f32)>,
    #[serde(default)]
    pub last_folder: Option<PathBuf>,
    #[serde(default)]
    pub open_files: Vec<PathBuf>,
    #[serde(default)]
    pub sidebar_width: Option<f32>,
    #[serde(default)]
    pub panel_height: Option<f32>,
    #[serde(default)]
    pub panel_visible: bool,
    #[serde(default)]
    pub command_history: Vec<String>,
    #[serde(default)]
    pub dual_left: Option<PathBuf>,
    #[serde(default)]
    pub dual_right: Option<PathBuf>,
    #[serde(default)]
    pub welcome_shown: bool,
}

impl State {
    pub fn load(paths: &Paths) -> State {
        std::fs::read_to_string(paths.state_file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths) {
        if std::fs::create_dir_all(&paths.state).is_err() {
            return;
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = crate::text::buffer::write_atomic(&paths.state_file(), text.as_bytes());
        }
    }

    pub fn add_recent_folder(&mut self, p: &Path) {
        self.recent_folders.retain(|x| x != p);
        self.recent_folders.insert(0, p.to_path_buf());
        self.recent_folders.truncate(20);
    }

    pub fn add_recent_file(&mut self, p: &Path) {
        self.recent_files.retain(|x| x != p);
        self.recent_files.insert(0, p.to_path_buf());
        self.recent_files.truncate(30);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonc_comments_and_trailing_commas() {
        let v = parse_jsonc("{\n // c\n \"a\": 1, /* x */ \"b\": \"//no\",\n}").unwrap_or_default();
        assert_eq!(v["a"], 1);
        assert_eq!(v["b"], "//no");
    }

    #[test]
    fn defaults_parse() {
        for d in DEFS {
            assert!(
                serde_json::from_str::<Value>(d.default).is_ok(),
                "default of {} is valid JSON",
                d.key
            );
        }
    }

    #[test]
    fn language_blocks_win() {
        let mut s = Settings::default();
        s.user.insert("editor.tabSize".into(), Value::from(2));
        let mut block = Map::new();
        block.insert("editor.tabSize".into(), Value::from(8));
        s.user.insert("[go]".into(), Value::Object(block));
        assert_eq!(s.num("editor.tabSize"), 2.0);
        assert_eq!(s.num_for("editor.tabSize", "go"), 8.0);
    }
}
