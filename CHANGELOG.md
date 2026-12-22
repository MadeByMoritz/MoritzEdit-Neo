# Changelog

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
