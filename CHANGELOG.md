# Changelog

## 1.0.3 – 2026-12-23

- **Sicherheit: eingebautes Terminal.** Eine Antwort des Terminals auf eine
  Abfrage (XTGETTCAP) gab Inhalt der Abfrage als Eingabe zurück. Eine Datei,
  die jemand mit `cat` ansieht, konnte so Text in die Befehlszeile schreiben
  und ausführen lassen. Das Terminal schickt nichts mehr zurück, was der
  Absender bestimmt. Das Update wird allen empfohlen.
- **Geräte und Pipes** werden nicht mehr als Text geladen. `/dev/zero` zu
  öffnen las, bis der Speicher voll war; eine Pipe ohne Schreiber blockierte
  das Fenster für immer.
- **Dateien, deren Name kein gültiges UTF-8 ist,** lassen sich öffnen.
- **Fenstertitel**, die länger sind, als eine Nachricht an den Compositor
  fassen kann, werden gekürzt, statt das Programm zu beenden.
- Die restlichen Skripte tragen den Lizenzvermerk.

## 1.0.2 – 2026-12-22

- **Lizenztexte der Bibliotheken liegen bei.** `THIRD-PARTY.md` nannte die
  eingebundenen Rust-Bibliotheken bisher nur. `THIRD-PARTY-LICENSES` enthält
  jetzt zu jeder den Lizenztext; Paket und Archiv bringen die Datei mit.
- Der Code erfüllt die Prüfungen von Clippy in Rust 1.100.

Der Editor selbst ist unverändert gegenüber 1.0.1.

## 1.0.1 – 2026-12-21

- **Debian-Paket:** `moritzedit-neo_1.0.1_amd64.deb` für Debian 13 und
  PinkStarOS. PinkPkg installiert und aktualisiert es mit
  `sudo pinkpkg install moritzedit-neo`.
- Manpage `mzneo(1)`.
- `packaging/build.sh` baut Paket, Archiv und `SHA256SUMS`.

Der Editor selbst ist unverändert gegenüber 1.0.0.

## 1.0.0 – 2026-12-20

Erste Version des grafischen Editors.
