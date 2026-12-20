// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The menu bar, laid out like the one of VS Code on Linux.

use orbit_i18n::tr;
use orbit_kit::widgets::{MenuBar, MenuItem};

use crate::wb::Workbench;

fn item(wb: &Workbench, label: &str, cmd: &str) -> MenuItem {
    let it = MenuItem::action(label, cmd);
    match wb.keymap.key_for(cmd) {
        Some(k) => it.shortcut(&k.display()),
        None => it,
    }
}

fn check(wb: &Workbench, label: &str, cmd: &str, on: bool) -> MenuItem {
    let it = MenuItem::check(label, cmd, on);
    match wb.keymap.key_for(cmd) {
        Some(k) => it.shortcut(&k.display()),
        None => it,
    }
}

fn sep() -> MenuItem {
    MenuItem::separator()
}

pub fn menubar(wb: &Workbench) -> MenuBar {
    let i = |l: &str, c: &str| item(wb, l, c);
    let recent: Vec<MenuItem> = wb
        .state
        .recent_folders
        .iter()
        .take(8)
        .map(|f| {
            MenuItem::action(
                &f.display().to_string().replace('&', "&&"),
                &format!("recent.open|{}", f.display()),
            )
        })
        .chain(std::iter::once(sep()))
        .chain(wb.state.recent_files.iter().take(8).map(|f| {
            MenuItem::action(
                &f.display().to_string().replace('&', "&&"),
                &format!("recent.open|{}", f.display()),
            )
        }))
        .chain([
            sep(),
            MenuItem::action(tr("&Weitere …"), "workbench.action.openRecent"),
        ])
        .collect();
    let file = vec![
        i(
            tr("&Neue Textdatei"),
            "workbench.action.files.newUntitledFile",
        ),
        i(tr("Neue &Datei …"), "workbench.action.files.newFile"),
        i(tr("Neues &Fenster"), "workbench.action.newWindow"),
        sep(),
        i(tr("Datei ö&ffnen …"), "workbench.action.files.openFile"),
        i(tr("&Ordner öffnen …"), "workbench.action.files.openFolder"),
        MenuItem::submenu(tr("&Zuletzt geöffnet"), recent),
        sep(),
        i(
            tr("Ordner zum &Arbeitsbereich hinzufügen …"),
            "workbench.action.addRootFolder",
        ),
        sep(),
        i(tr("&Speichern"), "workbench.action.files.save"),
        i(tr("Speichern &unter …"), "workbench.action.files.saveAs"),
        i(tr("A&lle speichern"), "workbench.action.files.saveAll"),
        sep(),
        check(
            wb,
            tr("Automatisch spei&chern"),
            "workbench.action.files.toggleAutoSave",
            wb.settings.str("files.autoSave") != "off",
        ),
        MenuItem::submenu(
            tr("&Einstellungen"),
            vec![
                i(tr("&Einstellungen"), "workbench.action.openSettings"),
                i(
                    tr("&Tastenkombinationen"),
                    "workbench.action.openGlobalKeybindings",
                ),
                i(tr("Benutzer-&Snippets"), "workbench.action.openSnippets"),
                sep(),
                i(tr("&Farbdesign"), "workbench.action.selectTheme"),
                i(
                    tr("&Anzeigesprache wechseln (Deutsch/English)"),
                    "moritzedit.changeLanguage",
                ),
            ],
        ),
        sep(),
        i(
            tr("Datei &wiederherstellen"),
            "workbench.action.files.revert",
        ),
        i(
            tr("Editor sc&hließen"),
            "workbench.action.closeActiveEditor",
        ),
        i(tr("Ordner schl&ießen"), "workbench.action.closeFolder"),
        i(tr("Fenster schließen"), "workbench.action.closeWindow"),
        sep(),
        i(tr("&Beenden"), "workbench.action.quit"),
    ];
    let edit = vec![
        i(tr("&Rückgängig"), "undo"),
        i(tr("&Wiederholen"), "redo"),
        sep(),
        i(tr("&Ausschneiden"), "editor.action.clipboardCutAction"),
        i(tr("&Kopieren"), "editor.action.clipboardCopyAction"),
        i(tr("&Einfügen"), "editor.action.clipboardPasteAction"),
        sep(),
        i(tr("&Suchen"), "actions.find"),
        i(tr("Erse&tzen"), "editor.action.startFindReplaceAction"),
        sep(),
        i(tr("In &Dateien suchen"), "workbench.action.findInFiles"),
        i(
            tr("In Dateien erset&zen"),
            "workbench.action.replaceInFiles",
        ),
        sep(),
        i(
            tr("&Zeilenkommentar umschalten"),
            "editor.action.commentLine",
        ),
        i(
            tr("&Blockkommentar umschalten"),
            "editor.action.blockComment",
        ),
        i(
            tr("Emmet: Abkürzung &erweitern"),
            "editor.emmet.action.expandAbbreviation",
        ),
    ];
    let selection = vec![
        i(tr("&Alles auswählen"), "editor.action.selectAll"),
        i(tr("Auswahl &erweitern"), "editor.action.smartSelect.expand"),
        i(
            tr("Auswahl &verkleinern"),
            "editor.action.smartSelect.shrink",
        ),
        sep(),
        i(
            tr("Zeile nach &oben kopieren"),
            "editor.action.copyLinesUpAction",
        ),
        i(
            tr("Zeile nach &unten kopieren"),
            "editor.action.copyLinesDownAction",
        ),
        i(
            tr("Zeile nach o&ben verschieben"),
            "editor.action.moveLinesUpAction",
        ),
        i(
            tr("Zeile nach u&nten verschieben"),
            "editor.action.moveLinesDownAction",
        ),
        i(
            tr("Auswahl &duplizieren"),
            "editor.action.duplicateSelection",
        ),
        sep(),
        i(
            tr("&Cursor oberhalb hinzufügen"),
            "editor.action.insertCursorAbove",
        ),
        i(
            tr("Cursor unterhalb &hinzufügen"),
            "editor.action.insertCursorBelow",
        ),
        i(
            tr("Cursor am &Ende jeder Zeile hinzufügen"),
            "editor.action.insertCursorAtEndOfEachLineSelected",
        ),
        i(
            tr("&Nächstes Vorkommen hinzufügen"),
            "editor.action.addSelectionToNextFindMatch",
        ),
        i(
            tr("Vorheriges Vorkommen &hinzufügen"),
            "editor.action.addSelectionToPreviousFindMatch",
        ),
        i(
            tr("A&lle Vorkommen auswählen"),
            "editor.action.selectHighlights",
        ),
        sep(),
        i(
            tr("&Spaltenauswahlmodus"),
            "editor.action.toggleColumnSelection",
        ),
    ];
    let view = vec![
        i(tr("&Befehlspalette …"), "workbench.action.showCommands"),
        i(tr("&Ansicht öffnen …"), "workbench.action.quickOpenView"),
        sep(),
        MenuItem::submenu(
            tr("&Darstellung"),
            vec![
                check(
                    wb,
                    tr("&Vollbild"),
                    "workbench.action.toggleFullScreen",
                    wb.fullscreen,
                ),
                check(
                    wb,
                    tr("&Zen-Modus"),
                    "workbench.action.toggleZenMode",
                    wb.zen,
                ),
                check(
                    wb,
                    tr("Zentriertes &Layout"),
                    "workbench.action.toggleCenteredLayout",
                    wb.centered,
                ),
                sep(),
                check(
                    wb,
                    tr("&Menüleiste"),
                    "workbench.action.toggleMenuBar",
                    wb.menu_visible,
                ),
                check(
                    wb,
                    tr("&Primäre Seitenleiste"),
                    "workbench.action.toggleSidebarVisibility",
                    wb.sidebar_visible,
                ),
                check(
                    wb,
                    tr("&Statusleiste"),
                    "workbench.action.toggleStatusbarVisibility",
                    wb.status_visible,
                ),
                check(
                    wb,
                    tr("Ak&tivitätsleiste"),
                    "workbench.action.toggleActivityBarVisibility",
                    wb.activity_visible,
                ),
                check(
                    wb,
                    tr("P&anel"),
                    "workbench.action.togglePanel",
                    wb.panel.visible,
                ),
                sep(),
                i(
                    tr("Seitenleiste nach &rechts"),
                    "workbench.action.toggleSidebarPosition",
                ),
                sep(),
                check(
                    wb,
                    tr("&Minimap"),
                    "editor.action.toggleMinimap",
                    wb.settings.bool("editor.minimap.enabled"),
                ),
                check(
                    wb,
                    tr("&Navigationspfad"),
                    "breadcrumbs.toggle",
                    wb.settings.bool("breadcrumbs.enabled"),
                ),
                check(
                    wb,
                    tr("&Fixierter Bildlauf"),
                    "editor.action.toggleStickyScroll",
                    wb.settings.bool("editor.stickyScroll.enabled"),
                ),
                check(
                    wb,
                    tr("&Leerraum anzeigen"),
                    "editor.action.toggleRenderWhitespace",
                    wb.settings.str("editor.renderWhitespace") == "all",
                ),
                sep(),
                i(tr("Ver&größern"), "workbench.action.zoomIn"),
                i(tr("Ver&kleinern"), "workbench.action.zoomOut"),
                i(tr("Zoom &zurücksetzen"), "workbench.action.zoomReset"),
            ],
        ),
        MenuItem::submenu(
            tr("Editor-&Layout"),
            vec![
                i(tr("&Rechts teilen"), "workbench.action.splitEditor"),
                i(tr("&Unten teilen"), "workbench.action.splitEditorDown"),
                i(
                    tr("Gruppen&anordnung umschalten"),
                    "workbench.action.toggleEditorGroupLayout",
                ),
                i(
                    tr("Alle Gruppen &verbinden"),
                    "workbench.action.joinAllGroups",
                ),
            ],
        ),
        sep(),
        i(tr("&Explorer"), "workbench.view.explorer"),
        i(tr("&Suche"), "workbench.view.search"),
        i(tr("&Quellcodeverwaltung"), "workbench.view.scm"),
        i(tr("&Ausführen"), "workbench.view.debug"),
        i(tr("&Zwei-Ordner-Ansicht"), "moritzedit.dualPane.toggle"),
        sep(),
        i(tr("&Probleme"), "workbench.actions.view.problems"),
        i(tr("A&usgabe"), "workbench.action.output.toggleOutput"),
        i(tr("Debug&konsole"), "workbench.debug.action.toggleRepl"),
        i(tr("&Terminal"), "workbench.action.terminal.toggleTerminal"),
        sep(),
        check(
            wb,
            tr("&Zeilenumbruch"),
            "editor.action.toggleWordWrap",
            wb.settings.str("editor.wordWrap") != "off",
        ),
    ];
    let go = vec![
        i(tr("&Zurück"), "workbench.action.navigateBack"),
        i(tr("&Vorwärts"), "workbench.action.navigateForward"),
        i(
            tr("&Letzte Bearbeitung"),
            "workbench.action.navigateToLastEditLocation",
        ),
        sep(),
        MenuItem::submenu(
            tr("Editor &wechseln"),
            vec![
                i(tr("&Nächster Editor"), "workbench.action.nextEditor"),
                i(tr("&Vorheriger Editor"), "workbench.action.previousEditor"),
                sep(),
                i(
                    tr("&Erste Gruppe"),
                    "workbench.action.focusFirstEditorGroup",
                ),
                i(
                    tr("&Zweite Gruppe"),
                    "workbench.action.focusSecondEditorGroup",
                ),
                i(
                    tr("&Dritte Gruppe"),
                    "workbench.action.focusThirdEditorGroup",
                ),
            ],
        ),
        sep(),
        i(tr("Gehe zu &Datei …"), "workbench.action.quickOpen"),
        i(
            tr("Gehe zu Symbol im &Arbeitsbereich …"),
            "workbench.action.showAllSymbols",
        ),
        sep(),
        i(
            tr("Gehe zu &Symbol im Editor …"),
            "workbench.action.gotoSymbol",
        ),
        i(tr("Gehe zu &Definition"), "editor.action.revealDefinition"),
        i(tr("Gehe zu D&eklaration"), "editor.action.goToDeclaration"),
        i(
            tr("Gehe zu &Typdefinition"),
            "editor.action.goToTypeDefinition",
        ),
        i(
            tr("Gehe zu &Implementierungen"),
            "editor.action.goToImplementation",
        ),
        i(tr("Gehe zu &Verweisen"), "editor.action.goToReferences"),
        sep(),
        i(tr("Gehe zu &Zeile/Spalte …"), "workbench.action.gotoLine"),
        i(tr("Gehe zu &Klammer"), "editor.action.jumpToBracket"),
        sep(),
        i(tr("&Nächstes Problem"), "editor.action.marker.nextInFiles"),
        i(
            tr("&Vorheriges Problem"),
            "editor.action.marker.prevInFiles",
        ),
    ];
    let run = vec![
        i(tr("Debuggen &starten"), "workbench.action.debug.start"),
        i(tr("&Ohne Debuggen ausführen"), "workbench.action.debug.run"),
        i(tr("Debuggen &beenden"), "workbench.action.debug.stop"),
        i(
            tr("Debuggen &neu starten"),
            "workbench.action.debug.restart",
        ),
        sep(),
        i(
            tr("&Konfigurationen öffnen"),
            "workbench.action.debug.configure",
        ),
        i(tr("Konfiguration &hinzufügen …"), "debug.addConfiguration"),
        sep(),
        i(tr("&Prozedurschritt"), "workbench.action.debug.stepOver"),
        i(tr("&Einzelschritt"), "workbench.action.debug.stepInto"),
        i(
            tr("Ausführen &bis Rücksprung"),
            "workbench.action.debug.stepOut",
        ),
        i(tr("&Fortsetzen"), "workbench.action.debug.continue"),
        sep(),
        i(
            tr("&Haltepunkt umschalten"),
            "editor.debug.action.toggleBreakpoint",
        ),
        i(
            tr("Be&dingter Haltepunkt …"),
            "editor.debug.action.conditionalBreakpoint",
        ),
        sep(),
        i(
            tr("Alle Haltepunkte &aktivieren"),
            "workbench.debug.viewlet.action.enableAllBreakpoints",
        ),
        i(
            tr("Alle Haltepunkte &deaktivieren"),
            "workbench.debug.viewlet.action.disableAllBreakpoints",
        ),
        i(
            tr("Alle Haltepunkte &entfernen"),
            "workbench.debug.viewlet.action.removeAllBreakpoints",
        ),
    ];
    let terminal = vec![
        i(tr("&Neues Terminal"), "workbench.action.terminal.new"),
        i(tr("Terminal &teilen"), "workbench.action.terminal.split"),
        sep(),
        i(tr("&Aufgabe ausführen …"), "workbench.action.tasks.runTask"),
        i(
            tr("&Buildaufgabe ausführen …"),
            "workbench.action.tasks.build",
        ),
        i(
            tr("Aktive &Datei ausführen"),
            "workbench.action.terminal.runActiveFile",
        ),
        i(
            tr("Ausgewählten &Text ausführen"),
            "workbench.action.terminal.runSelectedText",
        ),
        sep(),
        i(
            tr("Letzte Aufgabe &erneut ausführen"),
            "workbench.action.tasks.reRunTask",
        ),
        i(tr("Aufgabe b&eenden"), "workbench.action.tasks.terminate"),
        sep(),
        i(
            tr("Aufgaben &konfigurieren …"),
            "workbench.action.tasks.configureTaskRunner",
        ),
        i(
            tr("E&xternes Terminal öffnen"),
            "workbench.action.terminal.openNativeConsole",
        ),
    ];
    let help = vec![
        i(tr("&Willkommen"), "workbench.action.openWelcome"),
        i(
            tr("&Alle Befehle anzeigen"),
            "workbench.action.showCommands",
        ),
        i(
            tr("Editor-&Spielwiese"),
            "workbench.action.showInteractivePlayground",
        ),
        sep(),
        i(
            tr("&Tastenkürzel-Übersicht"),
            "workbench.action.keybindingsReference",
        ),
        i(
            tr("Zwei-Ordner-Ansicht: &Hilfe"),
            "moritzedit.dualPane.help",
        ),
        sep(),
        i(
            tr("&Leistungsdaten anzeigen"),
            "workbench.action.toggleDevTools",
        ),
        sep(),
        i(tr("&Info"), "workbench.action.showAbout"),
    ];
    MenuBar::new()
        .menu(tr("&Datei"), file)
        .menu(tr("&Bearbeiten"), edit)
        .menu(tr("&Auswahl"), selection)
        .menu(tr("A&nzeigen"), view)
        .menu(tr("&Gehe zu"), go)
        .menu(tr("A&usführen"), run)
        .menu(tr("&Terminal"), terminal)
        .menu(tr("&Hilfe"), help)
}
