# Blutdruck-App (Android)

[![Build Status](https://github.com/mogeldev/blutdruck-app/actions/workflows/build.yml/badge.svg)](https://github.com/mogeldev/blutdruck-app/actions/workflows/build.yml)

Android-App in Rust zum Erfassen von Blutdruckwerten (SYS, DIA, Puls mit Zeitpunkt) und der Einnahme der Blutdrucktablette.
Die Daten liegen in einer lokalen SQLite-Datenbank (`blutdruck.db`), die App hat keinen Internetzugriff.

## Installation

`Blutdruck.apk` aufs Handy kopieren und öffnen (ab Android 7, 64-Bit). Einmalig «Installation aus unbekannten Quellen» erlauben.
Ein Update von Version 1.x behält die Daten, siehe aber [Signatur](#signatur-und-updates).

Windows wird seit Version 2.0 nicht mehr unterstützt. Die Daten der letzten Windows-Version (1.3) lassen sich dort als `.db` exportieren und auf dem Handy importieren.

## Funktionen

- **Verlauf:** alle Einträge nach Tag gruppiert, farbige Markierung (grün = normal, gelb = hoch-normal, orange = erhöht, rot = deutlich erhöht), dazu der Durchschnitt der letzten 7 Tage und wann die letzte Tablette genommen wurde.
- **Messung / Tablette:** Datum und Uhrzeit sind auf «jetzt» vorausgefüllt. Das zuletzt verwendete Medikament wird vorgeschlagen.
- Ein Eintrag lässt sich antippen, um ihn zu bearbeiten oder zu löschen.
- **Daten:**
  - Export als `.db` (komplette SQLite-Datenbank)
  - Export als `.csv` (Semikolon, UTF-8, öffnet direkt in Excel)
  - Export als `.pdf`: Protokoll für den Arzt mit Durchschnittswerten (gesamt, morgens, abends), Verlaufsdiagramm und allen Einträgen. Zeitraum wählbar: 30 Tage, 90 Tage, 12 Monate oder alles
  - Import von `.db` oder `.csv`: Die Einträge werden **zusammengeführt**. Doppelte Einträge (gleicher Zeitpunkt und gleiche Werte) werden übersprungen.

CSV-Spalten: `typ;datum;uhrzeit;sys;dia;puls;medikament;notiz` (`typ` ist `messung` oder `tablette`, das Datum `yyyy-MM-dd` oder `dd.MM.yyyy`).

## Aufbau

| Ordner | Inhalt |
| --- | --- |
| `kern` | Fachlogik: Modell, SQLite, CSV, PDF-Bericht (mit Tests) |
| `ui` | Oberfläche mit [Leptos](https://leptos.dev), läuft als WebAssembly im WebView |
| `src-tauri` | Android-App mit [Tauri](https://tauri.app): verbindet Oberfläche, Datenbank und Dateidialoge |
| `src-tauri/gen/android` | von Tauri erzeugtes Gradle-Projekt, angepasst: Icon, Farben, Signatur, Berechtigungen, `MainActivity` |

## Selbst bauen

Benötigt: Rust, JDK 17+, Android SDK mit NDK (`ANDROID_HOME` und `NDK_HOME` gesetzt) und einmalig:

```bash
rustup target add wasm32-unknown-unknown aarch64-linux-android x86_64-linux-android
cargo install --locked tauri-cli@^2 trunk@^0.21
```

APK bauen (in `src-tauri`):

```bash
cargo tauri android build --apk --target aarch64 x86_64
```

Das APK liegt danach unter `src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk`.
Unter Windows darf der Projektordner nicht zu tief liegen (Pfad unter ~100 Zeichen), sonst scheitert der Gradle-Build am 260-Zeichen-Limit.

Tests der Fachlogik (im Hauptordner):

```bash
cargo test
```

### Signatur und Updates

Die APKs unter Releases sind ab 2.0.1 mit einem eigenen Release-Schlüssel signiert, der nicht im Repo liegt. Android nimmt Updates nur mit demselben Schlüssel an: Wer 2.0.0 oder älter installiert hat, muss die App einmal deinstallieren (Daten gehen dabei verloren, vorher exportieren).

Für eigene Release-Builds nennt die Gradle-Eigenschaft `blutdruck.keystore` in `~/.gradle/gradle.properties` eine Datei mit `storeFile` (relativ zu dieser Datei), `storePassword`, `keyAlias` und `keyPassword`. Fehlt sie, wird mit dem Debug-Schlüssel des PCs signiert.

Vor einem Update `version` und `versionCode` in `src-tauri/tauri.conf.json` erhöhen.

## Lizenz

MIT, siehe [LICENSE](LICENSE).
