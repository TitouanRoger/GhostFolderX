# GhostFolderX

[🇫🇷 Français](README.md) · 🇬🇧 English

Finds and cleans leftovers of uninstalled software on Windows 10/11: orphaned folders, registry keys, startup entries,
scheduled tasks, orphaned services, firewall rules, broken shortcuts, caches and temporary files.
Everything that gets removed goes through a **restorable quarantine**.

Written in Rust (egui), a single executable with no mandatory installation.

## Features

- **Scan** of the system drive, other fixed drives and custom folders, with a confidence score (0-100)
  explained in a tooltip on the "Confidence" column.
- **Targeted scan**: rescan only folders, registry, startup/tasks/firewall/shortcuts/services, or caches.
- **Leftovers**: orphaned / empty / log-and-tmp-only folders, Uninstall / App Paths / Applications keys, Run entries,
  scheduled tasks, orphaned Windows services (registry backup before removal, never checked by default), firewall rules,
  broken shortcuts (Desktop, Start Menu), folders left behind by uninstalled Microsoft Store apps, browser and app
  caches (Discord, Slack, VS Code…), crash dumps, Temp.
- **Group by program** or by location.
- **Preview before cleaning** (summary per category + list of items), **undo the last clean**,
  restorable quarantine with a per-batch content view, optional Windows restore point.
- **Open files**: detects the processes locking a folder (Restart Manager), right-click "Who is using this folder?",
  optional termination of blocking processes.
- **Disk space**: warning when the system drive is nearly full or the quarantine grows large.
- **History** of cleanings (date, items, space freed, running total).
- **Portable mode**: a `portable.flag` file next to the exe stores all settings, the quarantine and the logs in the neighbouring `data\` folder.
- Editable **exclusions**, **export** of the report (JSON / CSV) and of the log.
- Automatic **updates** from GitHub releases (SHA-256 verification), installation into the Start Menu.
- **Built-in uninstaller** (*Programs…* button): runs the program's own uninstaller, then looks for its leftovers.
- **Orphaned drivers and phantom devices** (advanced mode): the driver is backed up before removal.
- **Games and launchers**: folders, shader caches and workshop content of uninstalled Steam games, Epic/GOG/NVIDIA/AMD caches.
- **Safe / advanced mode**: by default only results with confidence ≥ 60% are shown; advanced mode shows everything.
- **Ignore** one item (× button) or a whole program (right-click).
- Dark, light or system theme.
- **Built-in uninstaller** (*Programs…* button): runs the program's own uninstaller, then looks for its leftovers.
- **Orphaned drivers and phantom devices** (advanced mode): the driver is backed up before removal.
- **Games and launchers**: folders, shader caches and workshop content of uninstalled Steam games, Epic/GOG/NVIDIA/AMD caches.
- **Safe / advanced mode**: by default only results with confidence ≥ 60% are shown; advanced mode shows everything.
- **Ignore** one item (× button) or a whole program (right-click).
- Dark, light or system theme.
- Scheduled background scan, notification area icon, launch with Windows.
- Interface in French, English, Spanish, German and Italian, more languages can be added with a simple JSON file.

## Screenshots

![Scan results](docs/screenshots/en/main.png)

| | |
|---|---|
| ![Group by program](docs/screenshots/en/group.png) | ![Preview before cleaning](docs/screenshots/en/confirm.png) |
| Group by program | Preview before cleaning |
| ![Quarantine](docs/screenshots/en/quarantine.png) | ![History](docs/screenshots/en/history.png) |
| Quarantine: contents of each batch | Cleaning history |
| ![Space analysis](docs/screenshots/en/treemap.png) | ![Settings](docs/screenshots/en/settings.png) |
| Space analysis | Settings |

*Screenshots taken with demonstration data.*

## Installation

From the [Releases](https://github.com/TitouanRoger/GhostFolderX/releases/latest) page:

- `GhostFolderX-Setup.exe`: installer (Program Files, Start Menu, Windows uninstaller).
- `GhostFolderX.exe`: portable version, run it directly. It can also install itself into the Start Menu:
  *Settings > Install to the Start menu* (or `GhostFolderX.exe --install`).

From the command line:

    winget install TitouanRoger.GhostFolderX
    scoop install https://raw.githubusercontent.com/TitouanRoger/GhostFolderX/main/packaging/scoop/ghostfolderx.json

The manifests live in `packaging/`; `packaging\update.ps1 -Version X.Y.Z` fills them with the release checksums (for winget, then submit the generated folder with `wingetcreate submit`). With Scoop the exe runs in portable mode: settings go in the app's persistent folder.

The program relaunches itself as administrator (UAC) to reach the whole system; `--no-elevate` skips the UAC prompt,
`--tray` starts minimised in the notification area.

## Keyboard shortcuts

| Key | Action |
|---|---|
| `F5` | Start the scan |
| `Ctrl+F` | Search |
| `Ctrl+A` | Check / uncheck all (visible items) |
| `Ctrl+E` | Export the report |
| `Ctrl+Enter` | Clean the selection |
| `Esc` | Close the open window |

## Console mode

    GhostFolderX.exe --scan --report report.json --min-conf 60
    GhostFolderX.exe --scan --clean --yes [--no-quarantine] [--kill]
    GhostFolderX.exe --install | --uninstall

## Building

Requirements: stable Rust (`rustup`) with the MSVC toolchain.

    cargo build --release        ->  target\release\ghostfolderx.exe   (or build.bat)
    cargo test                   (pure logic: scoring, allow-list, quarantine, CLI, translations…)

`build.bat` also builds the installer if [Inno Setup](https://jrsoftware.org/isinfo.php) is installed.

## Publishing a release

1. Update `version` in `Cargo.toml`.
2. Create and push the tag: `git tag v1.0.1 && git push origin v1.0.1`.
3. GitHub Actions (`.github/workflows/release.yml`) builds, tests and publishes the portable `GhostFolderX.exe`, the
   `GhostFolderX-Setup.exe` installer (Inno Setup) and their SHA-256 checksums to the release.
   Installed copies then offer the update.
4. Optional: SignPath signing as soon as the secret `SIGNPATH_API_TOKEN` and the variable `SIGNPATH_ORGANIZATION_ID` are set in the repository
   (configurations in `.signpath/`, slugs `exe` and `installer`, project `GhostFolderX`, policy `release-signing`). Without them, releases stay unsigned.
5. Once the release is published: `packaging\update.ps1 -Version X.Y.Z`, then `wingetcreate submit packaging\winget\X.Y.Z`.

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Author, reviewer and approver: [TitouanRoger](https://github.com/TitouanRoger).
- Privacy policy: this program does not transfer any information to other networked systems unless specifically requested by the user
  or the person installing it (update check against the GitHub API, which can be turned off in the settings).

## Languages

Texts live in `lang/<code>.json` (`fr.json` = reference, `en.json`, `es.json`, `de.json`, `it.json`), embedded in the executable.
To add or fix a language without recompiling: copy `lang/fr.json` to
`%ProgramData%\GhostFolderX\lang\<code>.json` (e.g. `pt.json`), translate the values and set `"_name"`.
It then appears in *Settings > Language*; missing keys fall back to French.

## Data

`%ProgramData%\GhostFolderX\`: `settings.json`, `ignore.json`, `history.json`, `Quarantine\`, `Logs\`, `lang\`.
In portable mode the same content is in `data\` next to the exe.

## License

[MIT](LICENSE)
