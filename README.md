# GhostFolderX

🇫🇷 Français · [🇬🇧 English](README.en.md)

Détecte et nettoie les résidus de logiciels désinstallés sous Windows 10/11 : dossiers orphelins, clés de registre,
entrées de démarrage, tâches planifiées, règles pare-feu, raccourcis cassés, caches et fichiers temporaires.
Tout ce qui est supprimé passe par une **quarantaine restaurable**.

Écrit en Rust (egui), exécutable unique sans installation obligatoire.

## Fonctions

- **Scan** du disque système, des autres disques fixes et de dossiers personnalisés, avec un score de confiance (0-100)
  expliqué au survol de la colonne « Confiance ».
- **Scan ciblé** : relancer uniquement les dossiers, le registre, le démarrage/tâches/pare-feu/raccourcis ou les caches.
- **Résidus** : dossiers orphelins / vides / ne contenant que des .log/.tmp, clés Uninstall / App Paths / Applications,
  entrées Run, tâches planifiées, services Windows orphelins (sauvegarde du registre avant suppression, jamais coché par défaut), règles pare-feu, raccourcis cassés (Bureau, menu Démarrer), dossiers laissés par des applications du Store désinstallées, caches de navigateurs
  et d'applications (Discord, Slack, VS Code…), crash dumps, Temp.
- **Regroupement par programme** ou par emplacement.
- **Aperçu avant nettoyage** (récapitulatif par catégorie + liste des éléments), **annulation du dernier nettoyage**,
  quarantaine restaurable, point de restauration Windows optionnel.
- **Fichiers ouverts** : détection des processus qui bloquent un dossier (Restart Manager), clic droit « Qui utilise ce dossier ? »,
  fermeture optionnelle des processus bloquants.
- **Espace disque** : alerte si le disque système est presque plein ou si la quarantaine devient volumineuse.
- **Historique** des nettoyages (date, éléments, espace libéré, total cumulé).
- **Mode portable** : un fichier `portable.flag` à côté de l'exe place tous les réglages, la quarantaine et les journaux dans le dossier `data\` voisin.
- **Exclusions** éditables, **export** du rapport (JSON / CSV) et du journal.
- **Mises à jour** automatiques depuis les releases GitHub (vérification SHA-256), installation dans le menu Démarrer.
- Scan planifié en arrière-plan, zone de notification, lancement avec Windows.
- Interface en français et en anglais, langues ajoutables par simple fichier JSON.

## Captures d'écran

![Résultats du scan](docs/screenshots/main.png)

| | |
|---|---|
| ![Regroupement par programme](docs/screenshots/group.png) | ![Aperçu avant nettoyage](docs/screenshots/confirm.png) |
| Regroupement par programme | Aperçu avant nettoyage |
| ![Quarantaine](docs/screenshots/quarantine.png) | ![Historique](docs/screenshots/history.png) |
| Quarantaine : contenu de chaque lot | Historique des nettoyages |
| ![Analyse de l'espace](docs/screenshots/treemap.png) | ![Paramètres](docs/screenshots/settings.png) |
| Analyse de l'espace | Paramètres |

*Captures réalisées avec des données de démonstration.*

## Installation

Depuis la page [Releases](https://github.com/TitouanRoger/GhostFolderX/releases/latest) :

- `GhostFolderX-Setup.exe` : installeur (Program Files, menu Démarrer, désinstallation Windows).
- `GhostFolderX.exe` : version portable, à lancer directement. Elle peut aussi s'installer seule dans le menu Démarrer :
  *Paramètres > Installer dans le menu Démarrer* (ou `GhostFolderX.exe --install`).

Le programme se relance en administrateur (UAC) pour accéder à tout le système ; `--no-elevate` évite l'UAC,
`--tray` démarre réduit dans la zone de notification.

## Raccourcis clavier

| Touche | Action |
|---|---|
| `F5` | Lancer le scan |
| `Ctrl+F` | Rechercher |
| `Ctrl+A` | Tout cocher / décocher (éléments visibles) |
| `Ctrl+E` | Exporter le rapport |
| `Ctrl+Entrée` | Nettoyer la sélection |
| `Échap` | Fermer la fenêtre ouverte |

## Mode console

    GhostFolderX.exe --scan --report rapport.json --min-conf 60
    GhostFolderX.exe --scan --clean --yes [--no-quarantine] [--kill]
    GhostFolderX.exe --install | --uninstall

## Compiler

Prérequis : Rust stable (`rustup`) avec la chaîne MSVC.

    cargo build --release        ->  target\release\ghostfolderx.exe   (ou build.bat)
    cargo test                   (logique pure : scoring, liste blanche, quarantaine, CLI, traductions…)

## Publier une version

1. Mettre à jour `version` dans `Cargo.toml`.
2. Créer et pousser le tag : `git tag v1.0.1 && git push origin v1.0.1`.
3. GitHub Actions (`.github/workflows/release.yml`) compile, teste puis publie la version portable `GhostFolderX.exe`, l'installeur `GhostFolderX-Setup.exe` (Inno Setup) et leurs empreintes
   SHA-256 dans la release. Les copies installées proposent alors la mise à jour.

## Langues

Les textes sont dans `lang/<code>.json` (`fr.json` = référence, `en.json`), intégrés à l'exécutable.
Pour ajouter ou corriger une langue sans recompiler : copier `lang/fr.json` en
`%ProgramData%\GhostFolderX\lang\<code>.json` (ex. `de.json`), traduire les valeurs et renseigner `"_name"`.
Elle apparaît dans *Paramètres > Langue* ; les clés absentes retombent sur le français.

## Données

`%ProgramData%\GhostFolderX\` : `settings.json`, `ignore.json`, `history.json`, `Quarantine\`, `Logs\`, `lang\`.
En mode portable, le même contenu se trouve dans `data\` à côté de l'exe.

## Licence

[MIT](LICENSE)
