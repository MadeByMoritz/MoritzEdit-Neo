// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Every command of the workbench with its VS Code id, its title for the
//! command palette and menus, and its default keys (Linux defaults of VS
//! Code, chords included). `keybindings.json` overrides them.

use orbit_i18n::mark;
use orbit_kit::event::{KeyEvent, Keysym};

/// Where a binding applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Everywhere.
    Global,
    /// The text editor has the focus.
    Editor,
    /// The integrated terminal has the focus.
    Terminal,
    /// The two-folder view has the focus.
    DualPane,
    /// A list or tree in the side bar has the focus.
    List,
    /// A debug session runs (checked before the global bindings).
    Debug,
}

#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub id: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub keys: &'static [&'static str],
    pub scope: Scope,
}

macro_rules! cmd {
    ($id:expr, $cat:expr, $title:expr, [$($k:expr),*]) => {
        Command { id: $id, category: $cat, title: $title, keys: &[$($k),*], scope: Scope::Global }
    };
    ($id:expr, $cat:expr, $title:expr, [$($k:expr),*], $scope:ident) => {
        Command { id: $id, category: $cat, title: $title, keys: &[$($k),*], scope: Scope::$scope }
    };
}

pub const FILE: &str = mark("Datei");
pub const EDIT: &str = mark("Bearbeiten");
pub const SEL: &str = mark("Auswahl");
pub const VIEW: &str = mark("Anzeigen");
pub const GO: &str = mark("Gehe zu");
pub const TERM: &str = mark("Terminal");
pub const HELP: &str = mark("Hilfe");
pub const PREF: &str = mark("Einstellungen");
pub const GIT: &str = mark("Git");
pub const DUAL: &str = mark("Zwei-Ordner");
pub const EDITOR: &str = mark("Editor");
pub const SEARCH: &str = mark("Suche");
pub const MD: &str = mark("Markdown");
pub const DEBUG: &str = mark("Debuggen");

pub static COMMANDS: &[Command] = &[
    // Palette and navigation
    cmd!(
        "workbench.action.showCommands",
        VIEW,
        mark("Befehlspalette …"),
        ["ctrl+shift+p", "f1"]
    ),
    cmd!(
        "workbench.action.quickOpen",
        GO,
        mark("Gehe zu Datei …"),
        ["ctrl+p", "ctrl+e"]
    ),
    cmd!(
        "workbench.action.gotoLine",
        GO,
        mark("Gehe zu Zeile/Spalte …"),
        ["ctrl+g"]
    ),
    cmd!(
        "workbench.action.gotoSymbol",
        GO,
        mark("Gehe zu Symbol im Editor …"),
        ["ctrl+shift+o"]
    ),
    cmd!(
        "workbench.action.showAllSymbols",
        GO,
        mark("Gehe zu Symbol im Arbeitsbereich …"),
        ["ctrl+t"]
    ),
    cmd!(
        "workbench.action.navigateBack",
        GO,
        mark("Zurück"),
        ["ctrl+alt+-"]
    ),
    cmd!(
        "workbench.action.navigateForward",
        GO,
        mark("Vorwärts"),
        ["ctrl+shift+-"]
    ),
    cmd!(
        "workbench.action.navigateToLastEditLocation",
        GO,
        mark("Zur letzten Bearbeitung"),
        ["ctrl+k ctrl+q"]
    ),
    cmd!(
        "workbench.action.openRecent",
        FILE,
        mark("Zuletzt geöffnet …"),
        ["ctrl+r"]
    ),
    cmd!(
        "workbench.action.showAllEditors",
        VIEW,
        mark("Alle Editoren nach Darstellung anzeigen"),
        ["ctrl+k ctrl+p"]
    ),
    cmd!(
        "workbench.action.quickOpenView",
        VIEW,
        mark("Ansicht öffnen …"),
        []
    ),
    // Files
    cmd!(
        "workbench.action.files.newUntitledFile",
        FILE,
        mark("Neue Textdatei"),
        ["ctrl+n"]
    ),
    cmd!(
        "workbench.action.files.newFile",
        FILE,
        mark("Neue Datei …"),
        ["ctrl+alt+super+n"]
    ),
    cmd!(
        "workbench.action.newWindow",
        FILE,
        mark("Neues Fenster"),
        ["ctrl+shift+n"]
    ),
    cmd!(
        "workbench.action.files.openFile",
        FILE,
        mark("Datei öffnen …"),
        ["ctrl+o"]
    ),
    cmd!(
        "workbench.action.files.openFolder",
        FILE,
        mark("Ordner öffnen …"),
        ["ctrl+k ctrl+o"]
    ),
    cmd!(
        "workbench.action.addRootFolder",
        FILE,
        mark("Ordner zum Arbeitsbereich hinzufügen …"),
        []
    ),
    cmd!(
        "workbench.action.closeFolder",
        FILE,
        mark("Ordner schließen"),
        ["ctrl+k f"]
    ),
    cmd!(
        "workbench.action.files.save",
        FILE,
        mark("Speichern"),
        ["ctrl+s"]
    ),
    cmd!(
        "workbench.action.files.saveAs",
        FILE,
        mark("Speichern unter …"),
        ["ctrl+shift+s"]
    ),
    cmd!(
        "workbench.action.files.saveAll",
        FILE,
        mark("Alle speichern"),
        ["ctrl+k s"]
    ),
    cmd!(
        "workbench.action.files.saveWithoutFormatting",
        FILE,
        mark("Ohne Formatierung speichern"),
        ["ctrl+k ctrl+shift+s"]
    ),
    cmd!(
        "workbench.action.files.revert",
        FILE,
        mark("Datei wiederherstellen"),
        []
    ),
    cmd!(
        "workbench.action.closeActiveEditor",
        VIEW,
        mark("Editor schließen"),
        ["ctrl+w", "ctrl+f4"]
    ),
    cmd!(
        "workbench.action.closeAllEditors",
        VIEW,
        mark("Alle Editoren schließen"),
        ["ctrl+k ctrl+w"]
    ),
    cmd!(
        "workbench.action.closeOtherEditors",
        VIEW,
        mark("Andere Editoren in der Gruppe schließen"),
        []
    ),
    cmd!(
        "workbench.action.closeEditorsToTheRight",
        VIEW,
        mark("Editoren rechts schließen"),
        []
    ),
    cmd!(
        "workbench.action.closeUnmodifiedEditors",
        VIEW,
        mark("Nicht geänderte Editoren schließen"),
        ["ctrl+k u"]
    ),
    cmd!(
        "workbench.action.closeEditorsInGroup",
        VIEW,
        mark("Alle Editoren der Gruppe schließen"),
        ["ctrl+k w"]
    ),
    cmd!(
        "workbench.action.reopenClosedEditor",
        VIEW,
        mark("Geschlossenen Editor wieder öffnen"),
        ["ctrl+shift+t"]
    ),
    cmd!(
        "workbench.action.keepEditor",
        VIEW,
        mark("Editor behalten"),
        ["ctrl+k enter"]
    ),
    cmd!(
        "workbench.action.pinEditor",
        VIEW,
        mark("Editor anheften"),
        ["ctrl+k shift+enter"]
    ),
    cmd!(
        "workbench.action.unpinEditor",
        VIEW,
        mark("Editor lösen"),
        []
    ),
    cmd!(
        "workbench.action.closeWindow",
        FILE,
        mark("Fenster schließen"),
        ["ctrl+shift+w", "alt+f4"]
    ),
    cmd!("workbench.action.quit", FILE, mark("Beenden"), ["ctrl+q"]),
    cmd!(
        "workbench.action.files.copyPathOfActiveFile",
        FILE,
        mark("Pfad der aktiven Datei kopieren"),
        ["ctrl+k p", "ctrl+alt+c"]
    ),
    cmd!(
        "workbench.action.files.copyRelativePathOfActiveFile",
        FILE,
        mark("Relativen Pfad der aktiven Datei kopieren"),
        ["ctrl+k ctrl+shift+alt+c", "ctrl+shift+alt+c"]
    ),
    cmd!(
        "revealFileInOS",
        FILE,
        mark("Enthaltenden Ordner öffnen"),
        ["ctrl+alt+r"]
    ),
    cmd!(
        "workbench.files.action.showActiveFileInExplorer",
        FILE,
        mark("Aktive Datei im Explorer zeigen"),
        []
    ),
    cmd!(
        "workbench.files.action.compareWithSaved",
        FILE,
        mark("Mit gespeicherter Version vergleichen"),
        ["ctrl+k d"]
    ),
    cmd!(
        "workbench.files.action.compareFileWith",
        FILE,
        mark("Aktive Datei vergleichen mit …"),
        []
    ),
    cmd!(
        "workbench.action.files.toggleAutoSave",
        FILE,
        mark("Automatisches Speichern umschalten"),
        []
    ),
    cmd!(
        "workbench.action.reloadWindow",
        VIEW,
        mark("Fenster neu laden"),
        ["ctrl+alt+shift+r"]
    ),
    // Edit
    cmd!("undo", EDIT, mark("Rückgängig"), ["ctrl+z"]),
    cmd!(
        "redo",
        EDIT,
        mark("Wiederholen"),
        ["ctrl+y", "ctrl+shift+z"]
    ),
    cmd!(
        "editor.action.clipboardCutAction",
        EDIT,
        mark("Ausschneiden"),
        ["ctrl+x", "shift+delete"]
    ),
    cmd!(
        "editor.action.clipboardCopyAction",
        EDIT,
        mark("Kopieren"),
        ["ctrl+c", "ctrl+insert"]
    ),
    cmd!(
        "editor.action.clipboardPasteAction",
        EDIT,
        mark("Einfügen"),
        ["ctrl+v", "shift+insert"]
    ),
    cmd!(
        "editor.action.selectAll",
        SEL,
        mark("Alles auswählen"),
        ["ctrl+a"]
    ),
    cmd!("actions.find", EDIT, mark("Suchen"), ["ctrl+f"]),
    cmd!(
        "editor.action.startFindReplaceAction",
        EDIT,
        mark("Ersetzen"),
        ["ctrl+h"]
    ),
    cmd!(
        "editor.action.nextMatchFindAction",
        EDIT,
        mark("Nächsten suchen"),
        ["f3"]
    ),
    cmd!(
        "editor.action.previousMatchFindAction",
        EDIT,
        mark("Vorherigen suchen"),
        ["shift+f3"]
    ),
    cmd!(
        "editor.action.nextSelectionMatchFindAction",
        EDIT,
        mark("Nächste Auswahl suchen"),
        ["ctrl+f3"]
    ),
    cmd!(
        "workbench.action.findInFiles",
        SEARCH,
        mark("In Dateien suchen"),
        ["ctrl+shift+f"]
    ),
    cmd!(
        "workbench.action.replaceInFiles",
        SEARCH,
        mark("In Dateien ersetzen"),
        ["ctrl+shift+h"]
    ),
    cmd!(
        "editor.action.commentLine",
        EDIT,
        mark("Zeilenkommentar umschalten"),
        ["ctrl+/", "ctrl+numpad_divide", "ctrl+#"],
        Editor
    ),
    cmd!(
        "editor.action.addCommentLine",
        EDIT,
        mark("Zeilenkommentar hinzufügen"),
        ["ctrl+k ctrl+c"],
        Editor
    ),
    cmd!(
        "editor.action.removeCommentLine",
        EDIT,
        mark("Zeilenkommentar entfernen"),
        ["ctrl+k ctrl+u"],
        Editor
    ),
    cmd!(
        "editor.action.blockComment",
        EDIT,
        mark("Blockkommentar umschalten"),
        ["ctrl+shift+a"],
        Editor
    ),
    cmd!(
        "editor.emmet.action.expandAbbreviation",
        EDIT,
        mark("Emmet: Abkürzung erweitern"),
        []
    ),
    // Selection
    cmd!(
        "editor.action.smartSelect.expand",
        SEL,
        mark("Auswahl erweitern"),
        ["shift+alt+right"],
        Editor
    ),
    cmd!(
        "editor.action.smartSelect.shrink",
        SEL,
        mark("Auswahl verkleinern"),
        ["shift+alt+left"],
        Editor
    ),
    cmd!(
        "editor.action.copyLinesUpAction",
        SEL,
        mark("Zeile nach oben kopieren"),
        ["ctrl+shift+alt+up"],
        Editor
    ),
    cmd!(
        "editor.action.copyLinesDownAction",
        SEL,
        mark("Zeile nach unten kopieren"),
        ["ctrl+shift+alt+down"],
        Editor
    ),
    cmd!(
        "editor.action.moveLinesUpAction",
        SEL,
        mark("Zeile nach oben verschieben"),
        ["alt+up"],
        Editor
    ),
    cmd!(
        "editor.action.moveLinesDownAction",
        SEL,
        mark("Zeile nach unten verschieben"),
        ["alt+down"],
        Editor
    ),
    cmd!(
        "editor.action.duplicateSelection",
        SEL,
        mark("Auswahl duplizieren"),
        []
    ),
    cmd!(
        "editor.action.insertCursorAbove",
        SEL,
        mark("Cursor oberhalb hinzufügen"),
        ["ctrl+shift+up", "shift+alt+up"],
        Editor
    ),
    cmd!(
        "editor.action.insertCursorBelow",
        SEL,
        mark("Cursor unterhalb hinzufügen"),
        ["ctrl+shift+down", "shift+alt+down"],
        Editor
    ),
    cmd!(
        "editor.action.insertCursorAtEndOfEachLineSelected",
        SEL,
        mark("Cursor am Ende jeder Zeile hinzufügen"),
        ["shift+alt+i"],
        Editor
    ),
    cmd!(
        "editor.action.addSelectionToNextFindMatch",
        SEL,
        mark("Nächstes Vorkommen hinzufügen"),
        ["ctrl+d"],
        Editor
    ),
    cmd!(
        "editor.action.addSelectionToPreviousFindMatch",
        SEL,
        mark("Vorheriges Vorkommen hinzufügen"),
        []
    ),
    cmd!(
        "editor.action.moveSelectionToNextFindMatch",
        SEL,
        mark("Letzte Auswahl zum nächsten Vorkommen verschieben"),
        ["ctrl+k ctrl+d"],
        Editor
    ),
    cmd!(
        "editor.action.selectHighlights",
        SEL,
        mark("Alle Vorkommen auswählen"),
        ["ctrl+shift+l"],
        Editor
    ),
    cmd!(
        "editor.action.changeAll",
        SEL,
        mark("Alle Vorkommen ändern"),
        ["ctrl+f2"],
        Editor
    ),
    cmd!(
        "cursorUndo",
        SEL,
        mark("Letzte Cursoraktion rückgängig"),
        ["ctrl+u"],
        Editor
    ),
    cmd!(
        "cursorRedo",
        SEL,
        mark("Letzte Cursoraktion wiederholen"),
        []
    ),
    cmd!(
        "expandLineSelection",
        SEL,
        mark("Zeilenauswahl erweitern"),
        ["ctrl+l"],
        Editor
    ),
    cmd!(
        "editor.action.toggleColumnSelection",
        SEL,
        mark("Spaltenauswahlmodus umschalten"),
        []
    ),
    cmd!(
        "removeSecondaryCursors",
        SEL,
        mark("Weitere Cursor entfernen"),
        []
    ),
    // Editor text
    cmd!(
        "editor.action.deleteLines",
        EDITOR,
        mark("Zeile löschen"),
        ["ctrl+shift+k"],
        Editor
    ),
    cmd!(
        "editor.action.insertLineAfter",
        EDITOR,
        mark("Zeile darunter einfügen"),
        ["ctrl+enter"],
        Editor
    ),
    cmd!(
        "editor.action.insertLineBefore",
        EDITOR,
        mark("Zeile darüber einfügen"),
        ["ctrl+shift+enter"],
        Editor
    ),
    cmd!(
        "editor.action.joinLines",
        EDITOR,
        mark("Zeilen verbinden"),
        []
    ),
    cmd!(
        "editor.action.transpose",
        EDITOR,
        mark("Zeichen um den Cursor vertauschen"),
        []
    ),
    cmd!(
        "editor.action.indentLines",
        EDITOR,
        mark("Zeile einrücken"),
        ["ctrl+]"],
        Editor
    ),
    cmd!(
        "editor.action.outdentLines",
        EDITOR,
        mark("Zeile ausrücken"),
        ["ctrl+["],
        Editor
    ),
    cmd!(
        "editor.action.jumpToBracket",
        GO,
        mark("Zur Klammer springen"),
        ["ctrl+shift+\\"],
        Editor
    ),
    cmd!(
        "editor.action.selectToBracket",
        SEL,
        mark("Bis zur Klammer auswählen"),
        []
    ),
    cmd!(
        "editor.action.removeBrackets",
        EDITOR,
        mark("Klammern entfernen"),
        ["ctrl+alt+backspace"],
        Editor
    ),
    cmd!(
        "editor.action.trimTrailingWhitespace",
        EDITOR,
        mark("Leerraum am Zeilenende entfernen"),
        ["ctrl+k ctrl+x"],
        Editor
    ),
    cmd!(
        "editor.action.transformToUppercase",
        EDITOR,
        mark("In Großbuchstaben umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToLowercase",
        EDITOR,
        mark("In Kleinbuchstaben umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToTitlecase",
        EDITOR,
        mark("In Titelschreibung umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToSnakecase",
        EDITOR,
        mark("In snake_case umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToCamelcase",
        EDITOR,
        mark("In camelCase umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToPascalcase",
        EDITOR,
        mark("In PascalCase umwandeln"),
        []
    ),
    cmd!(
        "editor.action.transformToKebabcase",
        EDITOR,
        mark("In kebab-case umwandeln"),
        []
    ),
    cmd!(
        "editor.action.sortLinesAscending",
        EDITOR,
        mark("Zeilen aufsteigend sortieren"),
        []
    ),
    cmd!(
        "editor.action.sortLinesDescending",
        EDITOR,
        mark("Zeilen absteigend sortieren"),
        []
    ),
    cmd!(
        "editor.action.removeDuplicateLines",
        EDITOR,
        mark("Doppelte Zeilen entfernen"),
        []
    ),
    cmd!(
        "editor.action.reverseLines",
        EDITOR,
        mark("Zeilen umkehren"),
        []
    ),
    cmd!(
        "editor.action.indentationToSpaces",
        EDITOR,
        mark("Einrückung in Leerzeichen umwandeln"),
        []
    ),
    cmd!(
        "editor.action.indentationToTabs",
        EDITOR,
        mark("Einrückung in Tabulatoren umwandeln"),
        []
    ),
    cmd!(
        "editor.action.indentUsingSpaces",
        EDITOR,
        mark("Mit Leerzeichen einrücken"),
        []
    ),
    cmd!(
        "editor.action.indentUsingTabs",
        EDITOR,
        mark("Mit Tabulatoren einrücken"),
        []
    ),
    cmd!(
        "editor.action.detectIndentation",
        EDITOR,
        mark("Einrückung aus Inhalt erkennen"),
        []
    ),
    cmd!(
        "editor.action.reindentlines",
        EDITOR,
        mark("Zeilen neu einrücken"),
        []
    ),
    cmd!(
        "editor.action.toggleWordWrap",
        VIEW,
        mark("Zeilenumbruch umschalten"),
        ["alt+z"]
    ),
    cmd!(
        "editor.action.toggleMinimap",
        VIEW,
        mark("Minimap umschalten"),
        []
    ),
    cmd!(
        "editor.action.toggleRenderWhitespace",
        VIEW,
        mark("Leerraum anzeigen umschalten"),
        []
    ),
    cmd!(
        "editor.action.toggleStickyScroll",
        VIEW,
        mark("Fixierten Bildlauf umschalten"),
        []
    ),
    cmd!(
        "editor.action.toggleTabFocusMode",
        VIEW,
        mark("Tab verschiebt Fokus umschalten"),
        ["ctrl+m"]
    ),
    cmd!(
        "editor.action.fontZoomIn",
        VIEW,
        mark("Editorschrift vergrößern"),
        []
    ),
    cmd!(
        "editor.action.fontZoomOut",
        VIEW,
        mark("Editorschrift verkleinern"),
        []
    ),
    cmd!(
        "editor.action.fontZoomReset",
        VIEW,
        mark("Editorschrift zurücksetzen"),
        []
    ),
    // Folding
    cmd!(
        "editor.fold",
        EDITOR,
        mark("Falten"),
        ["ctrl+shift+["],
        Editor
    ),
    cmd!(
        "editor.unfold",
        EDITOR,
        mark("Entfalten"),
        ["ctrl+shift+]"],
        Editor
    ),
    cmd!(
        "editor.toggleFold",
        EDITOR,
        mark("Faltung umschalten"),
        ["ctrl+k ctrl+l"],
        Editor
    ),
    cmd!(
        "editor.foldRecursively",
        EDITOR,
        mark("Rekursiv falten"),
        ["ctrl+k ctrl+["],
        Editor
    ),
    cmd!(
        "editor.unfoldRecursively",
        EDITOR,
        mark("Rekursiv entfalten"),
        ["ctrl+k ctrl+]"],
        Editor
    ),
    cmd!(
        "editor.foldAll",
        EDITOR,
        mark("Alle falten"),
        ["ctrl+k ctrl+0"],
        Editor
    ),
    cmd!(
        "editor.unfoldAll",
        EDITOR,
        mark("Alle entfalten"),
        ["ctrl+k ctrl+j"],
        Editor
    ),
    cmd!(
        "editor.foldAllBlockComments",
        EDITOR,
        mark("Alle Blockkommentare falten"),
        ["ctrl+k ctrl+/"],
        Editor
    ),
    cmd!(
        "editor.foldLevel1",
        EDITOR,
        mark("Ebene 1 falten"),
        ["ctrl+k ctrl+1"],
        Editor
    ),
    cmd!(
        "editor.foldLevel2",
        EDITOR,
        mark("Ebene 2 falten"),
        ["ctrl+k ctrl+2"],
        Editor
    ),
    cmd!(
        "editor.foldLevel3",
        EDITOR,
        mark("Ebene 3 falten"),
        ["ctrl+k ctrl+3"],
        Editor
    ),
    cmd!(
        "editor.foldLevel4",
        EDITOR,
        mark("Ebene 4 falten"),
        ["ctrl+k ctrl+4"],
        Editor
    ),
    // Language features
    cmd!(
        "editor.action.triggerSuggest",
        EDITOR,
        mark("Vorschläge anzeigen"),
        ["ctrl+space", "ctrl+i"],
        Editor
    ),
    cmd!(
        "editor.action.triggerParameterHints",
        EDITOR,
        mark("Parameterhinweise anzeigen"),
        ["ctrl+shift+space"],
        Editor
    ),
    cmd!(
        "editor.action.showHover",
        EDITOR,
        mark("Hinweis anzeigen"),
        ["ctrl+k ctrl+i"],
        Editor
    ),
    cmd!(
        "editor.action.revealDefinition",
        GO,
        mark("Gehe zu Definition"),
        ["f12"],
        Editor
    ),
    cmd!(
        "editor.action.revealDefinitionAside",
        GO,
        mark("Definition an der Seite öffnen"),
        ["ctrl+k f12"],
        Editor
    ),
    cmd!(
        "editor.action.peekDefinition",
        GO,
        mark("Definition einsehen"),
        ["ctrl+shift+f10"],
        Editor
    ),
    cmd!(
        "editor.action.goToDeclaration",
        GO,
        mark("Gehe zu Deklaration"),
        []
    ),
    cmd!(
        "editor.action.goToTypeDefinition",
        GO,
        mark("Gehe zu Typdefinition"),
        []
    ),
    cmd!(
        "editor.action.goToImplementation",
        GO,
        mark("Gehe zu Implementierungen"),
        ["ctrl+f12"],
        Editor
    ),
    cmd!(
        "editor.action.goToReferences",
        GO,
        mark("Gehe zu Verweisen"),
        ["shift+f12"],
        Editor
    ),
    cmd!(
        "references-view.findReferences",
        GO,
        mark("Alle Verweise suchen"),
        ["shift+alt+f12"],
        Editor
    ),
    cmd!(
        "editor.action.rename",
        EDITOR,
        mark("Symbol umbenennen"),
        ["f2"],
        Editor
    ),
    cmd!(
        "editor.action.formatDocument",
        EDITOR,
        mark("Dokument formatieren"),
        ["ctrl+shift+i"],
        Editor
    ),
    cmd!(
        "editor.action.formatSelection",
        EDITOR,
        mark("Auswahl formatieren"),
        ["ctrl+k ctrl+f"],
        Editor
    ),
    cmd!(
        "editor.action.quickFix",
        EDITOR,
        mark("Schnelle Korrektur …"),
        ["ctrl+."],
        Editor
    ),
    cmd!(
        "editor.action.sourceAction",
        EDITOR,
        mark("Quellaktion …"),
        []
    ),
    cmd!(
        "editor.action.organizeImports",
        EDITOR,
        mark("Importe organisieren"),
        ["shift+alt+o"],
        Editor
    ),
    cmd!(
        "editor.action.marker.next",
        GO,
        mark("Nächstes Problem"),
        ["alt+f8"],
        Editor
    ),
    cmd!(
        "editor.action.marker.prev",
        GO,
        mark("Vorheriges Problem"),
        ["shift+alt+f8"],
        Editor
    ),
    cmd!(
        "editor.action.marker.nextInFiles",
        GO,
        mark("Nächstes Problem in Dateien"),
        ["f8"]
    ),
    cmd!(
        "editor.action.marker.prevInFiles",
        GO,
        mark("Vorheriges Problem in Dateien"),
        ["shift+f8"]
    ),
    cmd!("editor.action.openLink", EDITOR, mark("Link öffnen"), []),
    cmd!(
        "editor.action.insertSnippet",
        EDITOR,
        mark("Snippet einfügen"),
        []
    ),
    cmd!(
        "editor.action.restartLanguageServer",
        EDITOR,
        mark("Sprachserver neu starten"),
        []
    ),
    cmd!(
        "workbench.action.editor.changeLanguageMode",
        EDITOR,
        mark("Sprachmodus ändern"),
        ["ctrl+k m"]
    ),
    cmd!(
        "workbench.action.editor.changeEOL",
        EDITOR,
        mark("Zeilenendesequenz ändern"),
        []
    ),
    cmd!(
        "workbench.action.editor.changeEncoding",
        EDITOR,
        mark("Dateikodierung ändern"),
        []
    ),
    cmd!(
        "editor.action.changeTabSize",
        EDITOR,
        mark("Tabulatorgröße ändern"),
        []
    ),
    // View
    cmd!(
        "workbench.action.toggleSidebarVisibility",
        VIEW,
        mark("Primäre Seitenleiste umschalten"),
        ["ctrl+b"]
    ),
    cmd!(
        "workbench.action.toggleSidebarPosition",
        VIEW,
        mark("Position der Seitenleiste umschalten"),
        []
    ),
    cmd!(
        "workbench.action.togglePanel",
        VIEW,
        mark("Panel umschalten"),
        ["ctrl+j"]
    ),
    cmd!(
        "workbench.action.toggleMaximizedPanel",
        VIEW,
        mark("Panel maximieren umschalten"),
        []
    ),
    cmd!(
        "workbench.action.toggleStatusbarVisibility",
        VIEW,
        mark("Statusleiste umschalten"),
        []
    ),
    cmd!(
        "workbench.action.toggleActivityBarVisibility",
        VIEW,
        mark("Aktivitätsleiste umschalten"),
        []
    ),
    cmd!(
        "workbench.action.toggleMenuBar",
        VIEW,
        mark("Menüleiste umschalten"),
        []
    ),
    cmd!(
        "breadcrumbs.toggle",
        VIEW,
        mark("Navigationspfad umschalten"),
        []
    ),
    cmd!(
        "workbench.action.toggleFullScreen",
        VIEW,
        mark("Vollbild umschalten"),
        ["f11"]
    ),
    cmd!(
        "workbench.action.toggleZenMode",
        VIEW,
        mark("Zen-Modus umschalten"),
        ["ctrl+k z"]
    ),
    cmd!(
        "workbench.action.toggleCenteredLayout",
        VIEW,
        mark("Zentriertes Layout umschalten"),
        []
    ),
    cmd!(
        "workbench.action.zoomIn",
        VIEW,
        mark("Vergrößern"),
        ["ctrl+=", "ctrl+shift+=", "ctrl+numpad_add", "ctrl++"]
    ),
    cmd!(
        "workbench.action.zoomOut",
        VIEW,
        mark("Verkleinern"),
        ["ctrl+-", "ctrl+numpad_subtract"]
    ),
    cmd!(
        "workbench.action.zoomReset",
        VIEW,
        mark("Zoom zurücksetzen"),
        ["ctrl+numpad0"]
    ),
    cmd!(
        "workbench.view.explorer",
        VIEW,
        mark("Explorer anzeigen"),
        ["ctrl+shift+e"]
    ),
    cmd!("workbench.view.search", VIEW, mark("Suche anzeigen"), []),
    cmd!(
        "workbench.view.scm",
        VIEW,
        mark("Quellcodeverwaltung anzeigen"),
        ["ctrl+shift+g"]
    ),
    cmd!(
        "workbench.view.debug",
        VIEW,
        mark("Ausführen und Debuggen anzeigen"),
        ["ctrl+shift+d"]
    ),
    cmd!("outline.focus", VIEW, mark("Gliederung anzeigen"), []),
    cmd!("timeline.focus", VIEW, mark("Zeitachse anzeigen"), []),
    cmd!(
        "workbench.actions.view.problems",
        VIEW,
        mark("Probleme anzeigen"),
        ["ctrl+shift+m"]
    ),
    cmd!(
        "workbench.action.output.toggleOutput",
        VIEW,
        mark("Ausgabe anzeigen"),
        ["ctrl+k ctrl+h"]
    ),
    cmd!(
        "workbench.debug.action.toggleRepl",
        VIEW,
        mark("Debugkonsole anzeigen"),
        ["ctrl+shift+y"]
    ),
    cmd!(
        "workbench.action.splitEditor",
        VIEW,
        mark("Editor teilen"),
        ["ctrl+\\"]
    ),
    cmd!(
        "workbench.action.splitEditorDown",
        VIEW,
        mark("Editor nach unten teilen"),
        ["ctrl+k ctrl+\\"]
    ),
    cmd!(
        "workbench.action.toggleEditorGroupLayout",
        VIEW,
        mark("Gruppenanordnung umschalten"),
        ["shift+alt+0"]
    ),
    cmd!(
        "workbench.action.joinAllGroups",
        VIEW,
        mark("Alle Editorgruppen verbinden"),
        []
    ),
    cmd!(
        "workbench.action.focusFirstEditorGroup",
        VIEW,
        mark("Erste Editorgruppe fokussieren"),
        ["ctrl+1"]
    ),
    cmd!(
        "workbench.action.focusSecondEditorGroup",
        VIEW,
        mark("Zweite Editorgruppe fokussieren"),
        ["ctrl+2"]
    ),
    cmd!(
        "workbench.action.focusThirdEditorGroup",
        VIEW,
        mark("Dritte Editorgruppe fokussieren"),
        ["ctrl+3"]
    ),
    cmd!(
        "workbench.action.moveEditorToNextGroup",
        VIEW,
        mark("Editor in nächste Gruppe verschieben"),
        ["ctrl+alt+right"]
    ),
    cmd!(
        "workbench.action.moveEditorToPreviousGroup",
        VIEW,
        mark("Editor in vorherige Gruppe verschieben"),
        ["ctrl+alt+left"]
    ),
    cmd!(
        "workbench.action.moveEditorLeftInGroup",
        VIEW,
        mark("Editor nach links verschieben"),
        ["ctrl+shift+pageup"]
    ),
    cmd!(
        "workbench.action.moveEditorRightInGroup",
        VIEW,
        mark("Editor nach rechts verschieben"),
        ["ctrl+shift+pagedown"]
    ),
    cmd!(
        "workbench.action.nextEditor",
        VIEW,
        mark("Nächster Editor"),
        ["ctrl+pagedown"]
    ),
    cmd!(
        "workbench.action.previousEditor",
        VIEW,
        mark("Vorheriger Editor"),
        ["ctrl+pageup"]
    ),
    cmd!(
        "workbench.action.quickOpenPreviousRecentlyUsedEditorInGroup",
        VIEW,
        mark("Zuletzt verwendeter Editor"),
        ["ctrl+tab"]
    ),
    cmd!(
        "workbench.action.quickOpenLeastRecentlyUsedEditorInGroup",
        VIEW,
        mark("Am längsten nicht verwendeter Editor"),
        ["ctrl+shift+tab"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex1",
        VIEW,
        mark("Editor 1 öffnen"),
        ["alt+1"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex2",
        VIEW,
        mark("Editor 2 öffnen"),
        ["alt+2"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex3",
        VIEW,
        mark("Editor 3 öffnen"),
        ["alt+3"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex4",
        VIEW,
        mark("Editor 4 öffnen"),
        ["alt+4"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex5",
        VIEW,
        mark("Editor 5 öffnen"),
        ["alt+5"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex6",
        VIEW,
        mark("Editor 6 öffnen"),
        ["alt+6"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex7",
        VIEW,
        mark("Editor 7 öffnen"),
        ["alt+7"]
    ),
    cmd!(
        "workbench.action.openEditorAtIndex8",
        VIEW,
        mark("Editor 8 öffnen"),
        ["alt+8"]
    ),
    cmd!(
        "workbench.action.lastEditorInGroup",
        VIEW,
        mark("Letzten Editor öffnen"),
        ["alt+9"]
    ),
    cmd!(
        "workbench.action.focusActiveEditorGroup",
        VIEW,
        mark("Aktive Editorgruppe fokussieren"),
        []
    ),
    cmd!(
        "workbench.action.focusSideBar",
        VIEW,
        mark("Seitenleiste fokussieren"),
        ["ctrl+0"]
    ),
    cmd!(
        "workbench.files.action.collapseExplorerFolders",
        VIEW,
        mark("Ordner im Explorer zuklappen"),
        []
    ),
    cmd!(
        "workbench.files.action.refreshFilesExplorer",
        VIEW,
        mark("Explorer aktualisieren"),
        []
    ),
    cmd!("explorer.newFile", FILE, mark("Neue Datei im Explorer"), []),
    cmd!(
        "explorer.newFolder",
        FILE,
        mark("Neuer Ordner im Explorer"),
        []
    ),
    // Markdown
    cmd!(
        "markdown.showPreview",
        MD,
        mark("Vorschau öffnen"),
        ["ctrl+shift+v"]
    ),
    cmd!(
        "markdown.showPreviewToSide",
        MD,
        mark("Vorschau an der Seite öffnen"),
        ["ctrl+k v"]
    ),
    // Run and debug
    cmd!(
        "workbench.action.debug.start",
        DEBUG,
        mark("Debuggen starten"),
        ["f5"]
    ),
    cmd!(
        "workbench.action.debug.run",
        DEBUG,
        mark("Ohne Debuggen ausführen"),
        ["ctrl+f5"]
    ),
    cmd!(
        "workbench.action.debug.stop",
        DEBUG,
        mark("Debuggen beenden"),
        ["shift+f5"]
    ),
    cmd!(
        "workbench.action.debug.restart",
        DEBUG,
        mark("Debuggen neu starten"),
        ["ctrl+shift+f5"]
    ),
    cmd!(
        "workbench.action.debug.continue",
        DEBUG,
        mark("Fortsetzen"),
        ["f5"],
        Debug
    ),
    cmd!(
        "workbench.action.debug.pause",
        DEBUG,
        mark("Anhalten"),
        ["f6"],
        Debug
    ),
    cmd!(
        "workbench.action.debug.stepOver",
        DEBUG,
        mark("Prozedurschritt"),
        ["f10"],
        Debug
    ),
    cmd!(
        "workbench.action.debug.stepInto",
        DEBUG,
        mark("Einzelschritt"),
        ["f11"],
        Debug
    ),
    cmd!(
        "workbench.action.debug.stepOut",
        DEBUG,
        mark("Ausführen bis Rücksprung"),
        ["shift+f11"],
        Debug
    ),
    cmd!(
        "editor.debug.action.toggleBreakpoint",
        DEBUG,
        mark("Haltepunkt umschalten"),
        ["f9"]
    ),
    cmd!(
        "editor.debug.action.conditionalBreakpoint",
        DEBUG,
        mark("Bedingten Haltepunkt hinzufügen …"),
        []
    ),
    cmd!(
        "workbench.debug.viewlet.action.removeAllBreakpoints",
        DEBUG,
        mark("Alle Haltepunkte entfernen"),
        []
    ),
    cmd!(
        "workbench.debug.viewlet.action.enableAllBreakpoints",
        DEBUG,
        mark("Alle Haltepunkte aktivieren"),
        []
    ),
    cmd!(
        "workbench.debug.viewlet.action.disableAllBreakpoints",
        DEBUG,
        mark("Alle Haltepunkte deaktivieren"),
        []
    ),
    cmd!(
        "debug.addConfiguration",
        DEBUG,
        mark("Konfiguration hinzufügen …"),
        []
    ),
    cmd!(
        "workbench.action.debug.configure",
        DEBUG,
        mark("launch.json öffnen"),
        []
    ),
    cmd!(
        "editor.debug.action.runToCursor",
        DEBUG,
        mark("Bis zum Cursor ausführen"),
        []
    ),
    cmd!(
        "workbench.action.tasks.runTask",
        TERM,
        mark("Aufgabe ausführen …"),
        []
    ),
    cmd!(
        "workbench.action.tasks.build",
        TERM,
        mark("Buildaufgabe ausführen …"),
        ["ctrl+shift+b"]
    ),
    cmd!(
        "workbench.action.tasks.test",
        TERM,
        mark("Testaufgabe ausführen …"),
        []
    ),
    cmd!(
        "workbench.action.tasks.reRunTask",
        TERM,
        mark("Letzte Aufgabe erneut ausführen"),
        []
    ),
    cmd!(
        "workbench.action.tasks.terminate",
        TERM,
        mark("Aufgabe beenden"),
        []
    ),
    cmd!(
        "workbench.action.tasks.configureTaskRunner",
        TERM,
        mark("Aufgaben konfigurieren …"),
        []
    ),
    cmd!(
        "workbench.action.terminal.runActiveFile",
        TERM,
        mark("Aktive Datei ausführen"),
        []
    ),
    cmd!(
        "workbench.action.terminal.runSelectedText",
        TERM,
        mark("Ausgewählten Text ausführen"),
        []
    ),
    // Terminal
    cmd!(
        "workbench.action.terminal.toggleTerminal",
        TERM,
        mark("Terminal umschalten"),
        ["ctrl+`", "ctrl+ö"]
    ),
    cmd!(
        "workbench.action.terminal.new",
        TERM,
        mark("Neues Terminal"),
        ["ctrl+shift+`", "ctrl+shift+ö"]
    ),
    cmd!(
        "workbench.action.terminal.split",
        TERM,
        mark("Terminal teilen"),
        ["ctrl+shift+5"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.kill",
        TERM,
        mark("Aktives Terminal beenden"),
        []
    ),
    cmd!(
        "workbench.action.terminal.clear",
        TERM,
        mark("Terminal leeren"),
        []
    ),
    cmd!(
        "workbench.action.terminal.copySelection",
        TERM,
        mark("Auswahl kopieren"),
        ["ctrl+shift+c"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.paste",
        TERM,
        mark("In Terminal einfügen"),
        ["ctrl+shift+v"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.selectAll",
        TERM,
        mark("Alles im Terminal auswählen"),
        []
    ),
    cmd!(
        "workbench.action.terminal.focusNext",
        TERM,
        mark("Nächstes Terminal"),
        []
    ),
    cmd!(
        "workbench.action.terminal.focusPrevious",
        TERM,
        mark("Vorheriges Terminal"),
        []
    ),
    cmd!(
        "workbench.action.terminal.scrollUp",
        TERM,
        mark("Nach oben rollen"),
        ["ctrl+shift+up"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.scrollDown",
        TERM,
        mark("Nach unten rollen"),
        ["ctrl+shift+down"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.scrollToTop",
        TERM,
        mark("Zum Anfang rollen"),
        ["ctrl+home"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.scrollToBottom",
        TERM,
        mark("Zum Ende rollen"),
        ["ctrl+end"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.openNativeConsole",
        TERM,
        mark("Externes Terminal öffnen"),
        ["ctrl+shift+c"]
    ),
    cmd!(
        "workbench.action.terminal.focusFind",
        TERM,
        mark("Im Terminal suchen"),
        ["ctrl+shift+f"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.findNext",
        TERM,
        mark("Im Terminal weitersuchen"),
        ["f3"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.findPrevious",
        TERM,
        mark("Im Terminal rückwärts suchen"),
        ["shift+f3"],
        Terminal
    ),
    cmd!(
        "workbench.action.terminal.sendSequence",
        TERM,
        mark("Text an das Terminal senden"),
        []
    ),
    cmd!(
        "workbench.action.terminal.hideFind",
        TERM,
        mark("Terminalsuche beenden"),
        []
    ),
    cmd!(
        "moritzedit.openKometSettings",
        TERM,
        mark("Komet-Einstellungen öffnen (Schrift, Farben, Prompt)"),
        []
    ),
    // Git
    cmd!("git.refresh", GIT, mark("Aktualisieren"), []),
    cmd!("git.init", GIT, mark("Repository initialisieren"), []),
    cmd!("git.clone", GIT, mark("Klonen"), []),
    cmd!("git.commit", GIT, mark("Commit"), []),
    cmd!("git.commitAll", GIT, mark("Alles committen"), []),
    cmd!("git.commitAmend", GIT, mark("Commit ergänzen (amend)"), []),
    cmd!(
        "git.stageAll",
        GIT,
        mark("Alle Änderungen bereitstellen"),
        []
    ),
    cmd!(
        "git.unstageAll",
        GIT,
        mark("Alle Änderungen aus dem Index nehmen"),
        []
    ),
    cmd!("git.stage", GIT, mark("Änderungen bereitstellen"), []),
    cmd!(
        "git.unstage",
        GIT,
        mark("Änderungen aus dem Index nehmen"),
        []
    ),
    cmd!("git.clean", GIT, mark("Änderungen verwerfen"), []),
    cmd!("git.cleanAll", GIT, mark("Alle Änderungen verwerfen"), []),
    cmd!("git.checkout", GIT, mark("Auschecken nach …"), []),
    cmd!("git.branch", GIT, mark("Branch erstellen …"), []),
    cmd!("git.deleteBranch", GIT, mark("Branch löschen …"), []),
    cmd!("git.merge", GIT, mark("Branch zusammenführen …"), []),
    cmd!("git.pull", GIT, mark("Pull"), []),
    cmd!("git.push", GIT, mark("Push"), []),
    cmd!("git.sync", GIT, mark("Synchronisieren"), []),
    cmd!("git.fetch", GIT, mark("Fetch"), []),
    cmd!("git.stash", GIT, mark("Stash"), []),
    cmd!(
        "git.stashPop",
        GIT,
        mark("Letzten Stash anwenden und entfernen"),
        []
    ),
    cmd!("git.openChange", GIT, mark("Änderungen öffnen"), []),
    cmd!("git.openFile", GIT, mark("Datei öffnen"), []),
    cmd!(
        "git.viewHistory",
        GIT,
        mark("Verlauf der Datei anzeigen"),
        []
    ),
    cmd!("git.blame", GIT, mark("Blame der Datei anzeigen"), []),
    // Preferences
    cmd!(
        "workbench.action.openSettings",
        PREF,
        mark("Einstellungen öffnen"),
        ["ctrl+,"]
    ),
    cmd!(
        "workbench.action.openSettingsJson",
        PREF,
        mark("Benutzereinstellungen öffnen (JSON)"),
        []
    ),
    cmd!(
        "workbench.action.openWorkspaceSettingsFile",
        PREF,
        mark("Arbeitsbereichseinstellungen öffnen (JSON)"),
        []
    ),
    cmd!(
        "workbench.action.openDefaultSettings",
        PREF,
        mark("Standardeinstellungen öffnen (JSON)"),
        []
    ),
    cmd!(
        "workbench.action.openGlobalKeybindings",
        PREF,
        mark("Tastenkombinationen öffnen"),
        ["ctrl+k ctrl+s"]
    ),
    cmd!(
        "workbench.action.openGlobalKeybindingsFile",
        PREF,
        mark("Tastenkombinationen öffnen (JSON)"),
        []
    ),
    cmd!(
        "workbench.action.selectTheme",
        PREF,
        mark("Farbdesign"),
        ["ctrl+k ctrl+t"]
    ),
    cmd!(
        "workbench.action.openSnippets",
        PREF,
        mark("Benutzer-Snippets konfigurieren"),
        []
    ),
    cmd!(
        "moritzedit.changeLanguage",
        PREF,
        mark("Anzeigesprache wechseln (Deutsch/English)"),
        ["alt+l"]
    ),
    // Help
    cmd!("workbench.action.openWelcome", HELP, mark("Willkommen"), []),
    cmd!(
        "moritzedit.chooseKeymap",
        PREF,
        mark("Tastenbelegung wählen: VS Code oder mzed"),
        []
    ),
    cmd!(
        "moritzedit.selectionMode",
        SEL,
        mark("Auswahl mit den Pfeiltasten beginnen (mzed)"),
        []
    ),
    cmd!(
        "moritzedit.cutLine",
        EDIT,
        mark("Auswahl oder Zeile ausschneiden, Zeilen sammeln (mzed)"),
        []
    ),
    cmd!(
        "moritzedit.insertFile",
        EDIT,
        mark("Andere Datei einfügen …"),
        []
    ),
    cmd!(
        "moritzedit.toggleLineNumbers",
        VIEW,
        mark("Zeilennummern ein/aus"),
        []
    ),
    cmd!("cursorEnd", SEL, mark("Zum Zeilenende"), []),
    cmd!("cursorHome", SEL, mark("Zum Zeilenanfang"), []),
    cmd!(
        "workbench.action.keybindingsReference",
        HELP,
        mark("Tastenkürzel-Übersicht"),
        ["ctrl+k ctrl+r"]
    ),
    cmd!(
        "workbench.action.showInteractivePlayground",
        HELP,
        mark("Editor-Spielwiese"),
        []
    ),
    cmd!("workbench.action.showAbout", HELP, mark("Info"), []),
    cmd!(
        "workbench.action.toggleDevTools",
        HELP,
        mark("Leistungsdaten anzeigen"),
        []
    ),
    // Two-folder view (from MoritzEdit)
    cmd!(
        "moritzedit.dualPane.toggle",
        DUAL,
        mark("Zwei-Ordner-Ansicht umschalten"),
        ["ctrl+alt+m"]
    ),
    cmd!(
        "moritzedit.dualPane.switchSide",
        DUAL,
        mark("Seite wechseln"),
        ["tab"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.mark",
        DUAL,
        mark("Markieren"),
        ["space", "insert"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.copy",
        DUAL,
        mark("Auf die andere Seite kopieren"),
        ["ctrl+k", "f5"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.move",
        DUAL,
        mark("Auf die andere Seite verschieben"),
        ["ctrl+v", "f6"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.delete",
        DUAL,
        mark("Löschen"),
        ["ctrl+d", "delete", "f8"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.rename",
        DUAL,
        mark("Umbenennen"),
        ["ctrl+u", "f2"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.newFile",
        DUAL,
        mark("Neue Datei"),
        ["ctrl+n"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.newFolder",
        DUAL,
        mark("Neuer Ordner"),
        ["ctrl+f", "f7"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.search",
        DUAL,
        mark("Dateien suchen"),
        ["ctrl+w"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.goto",
        DUAL,
        mark("Gehe zu Pfad"),
        ["ctrl+l"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.chmod",
        DUAL,
        mark("Rechte ändern"),
        ["ctrl+b"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.size",
        DUAL,
        mark("Ordnergröße berechnen"),
        ["ctrl+y"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.reload",
        DUAL,
        mark("Neu laden"),
        ["ctrl+r"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.toggleHidden",
        DUAL,
        mark("Versteckte Dateien umschalten"),
        ["ctrl+a"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.sort",
        DUAL,
        mark("Sortierung wechseln"),
        ["ctrl+s"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.openOpposite",
        DUAL,
        mark("Auf der anderen Seite öffnen"),
        ["ctrl+o"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.terminal",
        DUAL,
        mark("Terminal hier öffnen"),
        ["ctrl+t"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.home",
        DUAL,
        mark("Persönlicher Ordner"),
        ["~"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.openFolder",
        DUAL,
        mark("Als Arbeitsordner öffnen"),
        ["ctrl+enter"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.help",
        DUAL,
        mark("Hilfe zur Zwei-Ordner-Ansicht"),
        ["f1"],
        DualPane
    ),
    cmd!(
        "moritzedit.dualPane.close",
        DUAL,
        mark("Zwei-Ordner-Ansicht schließen"),
        ["f10", "escape"],
        DualPane
    ),
];

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// "Kategorie: Titel" in the current language.
pub fn label(c: &Command) -> String {
    format!(
        "{}: {}",
        orbit_i18n::tr_text(c.category),
        orbit_i18n::tr_text(c.title)
    )
}

/// One key with modifiers, e.g. `ctrl+shift+k`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stroke {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
    pub key: String,
}

impl Stroke {
    pub fn parse(s: &str) -> Option<Stroke> {
        let mut st = Stroke {
            ctrl: false,
            shift: false,
            alt: false,
            meta: false,
            key: String::new(),
        };
        let s = s.trim().to_lowercase();
        // A trailing "+" is the plus key ("ctrl++").
        let (mods, key) = if let Some(rest) = s.strip_suffix("++") {
            (rest, "+".to_owned())
        } else {
            match s.rsplit_once('+') {
                Some((m, k)) => (m, k.to_owned()),
                None => ("", s.clone()),
            }
        };
        for m in mods.split('+').filter(|m| !m.is_empty()) {
            match m {
                "ctrl" | "control" => st.ctrl = true,
                "shift" => st.shift = true,
                "alt" | "option" => st.alt = true,
                "meta" | "super" | "win" | "cmd" => st.meta = true,
                _ => return None,
            }
        }
        if key.is_empty() {
            return None;
        }
        st.key = key;
        Some(st)
    }

    /// The stroke of a key event, if it is something bindings can use.
    pub fn from_event(k: &KeyEvent) -> Option<Stroke> {
        let key = key_name(k)?;
        Some(Stroke {
            ctrl: k.mods.ctrl,
            // Typed symbols already carry shift in their character.
            shift: k.mods.shift,
            alt: k.mods.alt,
            meta: k.mods.logo,
            key,
        })
    }

    /// How it is shown in menus and the palette.
    pub fn display(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push(orbit_i18n::tr("Strg").to_owned());
        }
        if self.shift {
            parts.push(orbit_i18n::tr("Umschalt").to_owned());
        }
        if self.alt {
            parts.push("Alt".to_owned());
        }
        if self.meta {
            parts.push("Super".to_owned());
        }
        let key = match self.key.as_str() {
            "escape" => "Esc".to_owned(),
            "enter" => orbit_i18n::tr("Eingabe").to_owned(),
            "space" => orbit_i18n::tr("Leertaste").to_owned(),
            "backspace" => orbit_i18n::tr("Rücktaste").to_owned(),
            "delete" => orbit_i18n::tr("Entf").to_owned(),
            "insert" => orbit_i18n::tr("Einfg").to_owned(),
            "pageup" => orbit_i18n::tr("Bild auf").to_owned(),
            "pagedown" => orbit_i18n::tr("Bild ab").to_owned(),
            "home" => orbit_i18n::tr("Pos1").to_owned(),
            "end" => orbit_i18n::tr("Ende").to_owned(),
            "up" => "↑".to_owned(),
            "down" => "↓".to_owned(),
            "left" => "←".to_owned(),
            "right" => "→".to_owned(),
            "tab" => "Tab".to_owned(),
            k if k.starts_with("numpad") => k.replace("numpad_", "Num ").replace("numpad", "Num "),
            k => {
                let mut c = k.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().chain(c).collect(),
                    None => String::new(),
                }
            }
        };
        parts.push(key);
        parts.join("+")
    }
}

/// A key sequence: one stroke or a chord of two.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Chord(pub Vec<Stroke>);

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let strokes: Option<Vec<Stroke>> = s.split_whitespace().map(Stroke::parse).collect();
        let strokes = strokes?;
        (!strokes.is_empty() && strokes.len() <= 2).then_some(Chord(strokes))
    }

    pub fn display(&self) -> String {
        self.0
            .iter()
            .map(Stroke::display)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// US key names of the evdev codes for symbol keys, so shortcuts like
/// Ctrl+/ sit on the same physical key on every layout (like VS Code's
/// key code dispatch).
fn evdev_name(code: u32) -> Option<&'static str> {
    Some(match code {
        12 => "-",
        13 => "=",
        26 => "[",
        27 => "]",
        39 => ";",
        40 => "'",
        41 => "`",
        43 => "\\",
        51 => ",",
        52 => ".",
        53 => "/",
        86 => "oem_102",
        _ => return None,
    })
}

/// Name of the key in the binding syntax of VS Code.
pub fn key_name(k: &KeyEvent) -> Option<String> {
    let sym = k.keysym.0;
    let named = match sym {
        0xff08 => "backspace",
        0xff09 | 0xfe20 => "tab",
        0xff0d => "enter",
        0xff8d => "enter",
        0xff1b => "escape",
        0xffff => "delete",
        0xff63 => "insert",
        0xff50 => "home",
        0xff57 => "end",
        0xff51 => "left",
        0xff52 => "up",
        0xff53 => "right",
        0xff54 => "down",
        0xff55 => "pageup",
        0xff56 => "pagedown",
        0x20 => "space",
        0xff67 => "contextmenu",
        0xffab => "numpad_add",
        0xffad => "numpad_subtract",
        0xffaa => "numpad_multiply",
        0xffaf => "numpad_divide",
        0xffb0 | 0xff9e => "numpad0",
        // Modifiers alone are no shortcut.
        0xffe1..=0xffee | 0xfe03 => return None,
        s @ 0xffbe..=0xffd5 => {
            return Some(format!("f{}", s - 0xffbe + 1));
        }
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    if let Some(c) = Keysym(sym).letter() {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_string());
        }
    }
    if let Some(name) = k.evdev.and_then(evdev_name) {
        return Some(name.to_owned());
    }
    // Digits typed with shift on some layouts come as symbols; the evdev
    // code tells the digit.
    if let Some(code) = k.evdev {
        if (2..=11).contains(&code) {
            let d = if code == 11 { 0 } else { code - 1 };
            return Some(d.to_string());
        }
    }
    if let Some(c) = char::from_u32(sym) {
        if !c.is_control() {
            return Some(c.to_lowercase().to_string());
        }
    }
    k.text
        .as_ref()
        .and_then(|t| t.chars().next())
        .map(|c| c.to_lowercase().to_string())
}

/// A resolved binding.
#[derive(Debug, Clone)]
pub struct Binding {
    pub chord: Chord,
    pub command: String,
    pub scope: Scope,
    /// Arguments from keybindings.json (`"args"`).
    pub args: Option<serde_json::Value>,
}

/// All bindings: defaults, then the user's.
#[derive(Debug, Clone, Default)]
pub struct Keymap {
    pub bindings: Vec<Binding>,
}

/// Result of feeding a key to the keymap.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    None,
    /// First stroke of a chord: wait for the second.
    Pending,
    Command(String, Option<serde_json::Value>),
}

impl Keymap {
    pub fn defaults() -> Keymap {
        let mut bindings = Vec::new();
        for c in COMMANDS {
            for k in c.keys {
                if let Some(chord) = Chord::parse(k) {
                    bindings.push(Binding {
                        chord,
                        command: c.id.to_owned(),
                        scope: c.scope,
                        args: None,
                    });
                }
            }
        }
        Keymap { bindings }
    }

    /// Defaults, the layout `preset` ("vscode" or "mzed"), then
    /// `keybindings.json` (array of {key, command, when}). A command
    /// starting with `-` removes a binding.
    pub fn load(path: &std::path::Path, preset: &str) -> (Keymap, Option<String>) {
        let mut map = Self::defaults();
        if preset == "mzed" {
            // mzed's keys go before the defaults, so they win in the
            // editor; the user's own bindings still win over them.
            let extra: Vec<Binding> = MZED_KEYS
                .iter()
                .filter_map(|(key, command, scope)| {
                    Some(Binding {
                        chord: Chord::parse(key)?,
                        command: (*command).to_owned(),
                        scope: *scope,
                        args: None,
                    })
                })
                .collect();
            map.bindings.splice(0..0, extra);
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return (map, None);
        };
        let value = match crate::settings::parse_jsonc(&text) {
            Ok(v) => v,
            Err(e) => return (map, Some(e)),
        };
        let Some(list) = value.as_array() else {
            return (map, None);
        };
        for item in list {
            let (Some(key), Some(command)) = (
                item.get("key").and_then(|v| v.as_str()),
                item.get("command").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            let Some(chord) = Chord::parse(key) else {
                continue;
            };
            let when = item.get("when").and_then(|v| v.as_str()).unwrap_or("");
            let scope = scope_of_when(when);
            if let Some(removed) = command.strip_prefix('-') {
                map.bindings
                    .retain(|b| !(b.command == removed && b.chord == chord));
                continue;
            }
            // User bindings come first so they win.
            map.bindings.insert(
                0,
                Binding {
                    chord,
                    command: command.to_owned(),
                    scope,
                    args: item.get("args").cloned(),
                },
            );
        }
        (map, None)
    }

    /// Look up `pending` + `stroke` in the given scopes (most specific
    /// first).
    pub fn resolve(&self, pending: Option<&Stroke>, stroke: &Stroke, scopes: &[Scope]) -> Resolved {
        let mut has_prefix = false;
        for scope in scopes {
            for b in self.bindings.iter().filter(|b| b.scope == *scope) {
                match (pending, b.chord.0.as_slice()) {
                    (None, [one]) if one == stroke => {
                        return Resolved::Command(b.command.clone(), b.args.clone());
                    }
                    (None, [first, _]) if first == stroke => has_prefix = true,
                    (Some(p), [first, second]) if first == p && second == stroke => {
                        return Resolved::Command(b.command.clone(), b.args.clone());
                    }
                    _ => {}
                }
            }
        }
        if has_prefix {
            Resolved::Pending
        } else {
            Resolved::None
        }
    }

    /// The first key of a command, for menus.
    pub fn key_for(&self, command: &str) -> Option<&Chord> {
        self.bindings
            .iter()
            .find(|b| b.command == command)
            .map(|b| &b.chord)
    }

    pub fn keys_for(&self, command: &str) -> Vec<&Chord> {
        self.bindings
            .iter()
            .filter(|b| b.command == command)
            .map(|b| &b.chord)
            .collect()
    }
}

/// The keys of mzed, the editor of MoritzEdit, for those who know them
/// (setting `moritzedit.keymap`: "mzed"). Like nano, with Ctrl+C, Ctrl+V
/// and Ctrl+Z as everywhere.
pub const MZED_KEYS: &[(&str, &str, Scope)] = &[
    ("ctrl+o", "workbench.action.files.saveAs", Scope::Editor),
    (
        "ctrl+x",
        "workbench.action.closeActiveEditor",
        Scope::Editor,
    ),
    ("ctrl+a", "moritzedit.selectionMode", Scope::Editor),
    ("ctrl+k", "moritzedit.cutLine", Scope::Editor),
    (
        "ctrl+u",
        "editor.action.clipboardPasteAction",
        Scope::Editor,
    ),
    ("ctrl+y", "redo", Scope::Editor),
    ("ctrl+w", "actions.find", Scope::Editor),
    ("alt+w", "editor.action.nextMatchFindAction", Scope::Editor),
    (
        "ctrl+\\",
        "editor.action.startFindReplaceAction",
        Scope::Editor,
    ),
    ("ctrl+l", "workbench.action.gotoLine", Scope::Editor),
    ("ctrl+shift+-", "workbench.action.gotoLine", Scope::Editor),
    ("ctrl+r", "moritzedit.insertFile", Scope::Editor),
    ("alt+d", "editor.action.copyLinesDownAction", Scope::Editor),
    ("alt+n", "moritzedit.toggleLineNumbers", Scope::Editor),
    (
        "ctrl+g",
        "workbench.action.keybindingsReference",
        Scope::Editor,
    ),
    ("ctrl+e", "cursorEnd", Scope::Editor),
];

/// The scope a `when` clause of keybindings.json means.
pub fn scope_of_when(when: &str) -> Scope {
    if when.contains("terminalFocus") {
        Scope::Terminal
    } else if when.contains("inDebugMode") {
        Scope::Debug
    } else if when.contains("dualPaneFocus") {
        Scope::DualPane
    } else if when.contains("listFocus") || when.contains("explorerViewletFocus") {
        Scope::List
    } else if when.contains("editorTextFocus") || when.contains("editorFocus") {
        Scope::Editor
    } else {
        Scope::Global
    }
}

/// The when clause written for a scope.
pub fn when_of_scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "",
        Scope::Editor => "editorTextFocus",
        Scope::Terminal => "terminalFocus",
        Scope::DualPane => "dualPaneFocus",
        Scope::List => "listFocus",
        Scope::Debug => "inDebugMode",
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn mzed_layout_wins_in_the_editor_only() {
        let none = std::path::Path::new("/nonexistent/keybindings.json");
        let (km, _) = Keymap::load(none, "mzed");
        let s = |k: &str| Stroke::parse(k).unwrap_or_else(|| panic!("{k}"));
        let ed = [Scope::Editor, Scope::Global];
        assert_eq!(
            km.resolve(None, &s("ctrl+o"), &ed),
            Resolved::Command("workbench.action.files.saveAs".into(), None)
        );
        assert_eq!(
            km.resolve(None, &s("ctrl+k"), &ed),
            Resolved::Command("moritzedit.cutLine".into(), None)
        );
        assert_eq!(
            km.resolve(None, &s("ctrl+o"), &[Scope::Global]),
            Resolved::Command("workbench.action.files.openFile".into(), None)
        );
        let (vs, _) = Keymap::load(none, "vscode");
        assert_eq!(vs.resolve(None, &s("ctrl+k"), &ed), Resolved::Pending);
    }
    use super::*;

    #[test]
    fn parse_strokes_and_chords() {
        let c = Chord::parse("ctrl+k ctrl+s");
        assert!(c.is_some());
        assert_eq!(Stroke::parse("ctrl++").map(|s| s.key), Some("+".into()));
        assert_eq!(
            Stroke::parse("shift+alt+down").map(|s| (s.shift, s.alt)),
            Some((true, true))
        );
        assert!(Stroke::parse("hyper+x").is_none());
    }

    #[test]
    fn all_default_keys_parse() {
        for c in COMMANDS {
            for k in c.keys {
                assert!(Chord::parse(k).is_some(), "{} of {}", k, c.id);
            }
        }
    }

    #[test]
    fn chords_resolve() {
        let map = Keymap::defaults();
        let ctrl_k = Stroke::parse("ctrl+k");
        let ctrl_s = Stroke::parse("ctrl+s");
        let (Some(ctrl_k), Some(ctrl_s)) = (ctrl_k, ctrl_s) else {
            panic!("strokes parse");
        };
        assert_eq!(
            map.resolve(None, &ctrl_k, &[Scope::Editor, Scope::Global]),
            Resolved::Pending
        );
        assert_eq!(
            map.resolve(Some(&ctrl_k), &ctrl_s, &[Scope::Editor, Scope::Global]),
            Resolved::Command("workbench.action.openGlobalKeybindings".into(), None)
        );
        assert_eq!(
            map.resolve(None, &ctrl_s, &[Scope::Global]),
            Resolved::Command("workbench.action.files.save".into(), None)
        );
        // In the two-folder view Ctrl+K copies, as in MoritzEdit.
        assert_eq!(
            map.resolve(None, &ctrl_k, &[Scope::DualPane, Scope::Global]),
            Resolved::Command("moritzedit.dualPane.copy".into(), None)
        );
    }
}
