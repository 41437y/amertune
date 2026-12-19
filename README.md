<div align="center">

# amertune

Fork d'[AMER](https://github.com/MorizBrasco/amer) par **41437** — exes taillés pour chaque famille de processeur, première personne, et un lanceur léger.<br/>
AMER fork by **41437** — per-CPU builds, first person, and a lightweight launcher.

[Français](#français) | [English](#english) | [Crédits / Credits](CREDITS.md) | [GPL-3.0](LICENSE)

</div>

# Français

## Ce qu'amertune ajoute à AMER

- **Un exe par famille de processeur** : le lanceur choisit tout seul celui qui va à ton processeur (voir le tableau plus bas).
- **Première personne** : visée réglable, trois champs de vision (à pied, en visée, en véhicule), cycle des caméras.
- **Compteur F12** : images réelles et affichées, avec l'indication « Smooth » quand le rythme des images est régulier.
- **Distance de détail dynamique** (reprise d'AURA) : elle baisse sous 25 images réelles par seconde et remonte au-dessus de 29.
- **Instructions de la console remplacées sur les processeurs Intel** (reprise d'AURA) : remplacées une fois pour toutes au lieu de provoquer une exception à chaque passage.
- **Décompression rapide** via libdeflate (reprise de PengVIn).
- **Vignettage et flou de profondeur retirés** (repris de PengVIn).
- **Amertune Launcher** : un lanceur simple, décrit plus bas.

## Configuration requise

La même qu'AMER : Windows 10 ou 11 64 bits, une carte RTX 20 ou plus récente ou une RX 6000 ou plus récente (6 Go de mémoire vidéo au minimum), 16 Go de mémoire vive avec un fichier d'échange sur SSD. Les détails sont dans le [README d'AMER](docs/README-AMER.md).

## Installation

1. Télécharge la dernière archive depuis la page [Releases](https://github.com/41437y/amertune/releases) et extrais-la sur un SSD.
2. Lance **`AmertuneLauncher.exe`**. Si Windows SmartScreen s'affiche (l'exe n'est pas signé), clique sur **Informations complémentaires → Exécuter quand même**, ou compile-le toi-même (voir plus bas).
3. Clique sur **Parcourir…** et choisis le dossier du jeu, celui qui contient `game_scarlett_master.exe`.
4. Règle les options, puis clique sur **JOUER**. Les fichiers DLSS, FSR, Streamline et MFG Unlocker se téléchargent d'eux-mêmes au premier lancement : ils ne sont jamais fournis dans l'archive.

La première partie compile les shaders : elle saccade au début. Pour les compiler d'un coup avant de jouer, utilise une fois **Compile Shaders** dans `AmerLauncher.exe`, fourni dans l'archive.

## Amertune Launcher

| Réglage | Rôle |
|---|---|
| Dossier du jeu | Enregistré dans `game-dir.txt` (partagé avec AmerLauncher). |
| Processeur | Automatique, ou une famille au choix. Si l'exe de la famille manque, `bin\larp.exe` est utilisé. |
| Version | Series S ou Series X. |
| Mise à l'échelle | DLSS (cartes NVIDIA), FSR ou aucune, avec la qualité (de 0.333 à natif) et la netteté. |
| Génération d'images | Désactivée, x2, x3 ou x4. Sur RTX 20 et 30, x3 et x4 passent par MFG Unlocker. |
| Intro | La passer ou non. |
| Verrou 6 Go | Tier A et interface en demi-résolution, pour les cartes de 6 Go. |
| Verrou 8 Go | Budget de 6400 Mo et aucune texture gardée en réserve, pour les cartes de 8 Go. |

Le lanceur se ferme dès que la fenêtre du jeu apparaît. Si le jeu s'arrête avant, il reste ouvert et affiche la fin du journal (`logs\play.log`).

### Raccourci de lancement

**Créer un raccourci de lancement…** pose un raccourci **Amertune** sur le Bureau. Il lance un fichier `amertune-jouer.cmd` fait d'après tes choix :

- **les applis à fermer pendant la partie**, choisies dans une liste : navigateurs, launchers (Steam, Epic, GOG, EA, Ubisoft…), Xbox Game Bar, application Xbox, OneDrive, Windows Update, et d'autres ;
- **Discord** : sa mémoire vidée toutes les 30 secondes ;
- **le plan d'alimentation « Performances élevées »** ;
- **Microsoft Defender** : sa protection en temps réel coupée pendant la partie ;
- **passer l'intro** ;
- **lancer le jeu directement**, sans ouvrir le lanceur.

Tout est rétabli à la fermeture du jeu, sauf le plan d'alimentation. Fermer des services demande les droits administrateur : Windows les demande au lancement. En lancement direct, le `.cmd` garde les réglages du lanceur au moment de sa création : recrée-le après un changement.

### Variables en plus

Pour les utilisateurs avancés : chaque ligne `NOM=valeur` d'un fichier `amertune-env.ini`, à côté du lanceur, est ajoutée au lancement, après les réglages du lanceur.

## Quelle famille de processeur ?

Le lanceur la détecte ; le tableau sert si tu veux la choisir toi-même.

| Exe | Pour |
|---|---|
| `larp-alderlake.exe` | Intel Core 12e, 13e et 14e génération |
| `larp-znver4.exe` | AMD Ryzen 7000 et plus récents (Zen 4, Zen 5) |
| `larp-x86-64-v4.exe` | Autres processeurs avec AVX-512 |
| `larp-x86-64-v3.exe` | Processeurs avec AVX2 : Intel 4e génération et plus, AMD Ryzen 1000 à 5000 |
| `larp-x86-64-v2.exe` | Tous les autres (version générique) |

Un exe d'une famille que ton processeur ne connaît pas plante au démarrage : le lanceur prévient avant.

## Compiler soi-même

Il faut Rust (la version de `rust-toolchain.toml`) et les outils de compilation C++ de Visual Studio. Depuis le dossier du dépôt, dans PowerShell :

```powershell
.\tools\build-cpu-exes.ps1 -BinDir C:\chemin\vers\amertune\bin
```

compile les cinq exes (une seule famille : `-Families znver4`), et

```powershell
.\launcher-tune\build-launcher.ps1
```

compile le lanceur avec le compilateur fourni avec Windows.

## Licence et crédits

GNU GPL v3 ou ultérieure, comme AMER et larp. Le code source est ce dépôt. Les crédits complets (larp, AMER, VODKA, AURA, PengVIn…) sont dans [CREDITS.md](CREDITS.md).

---

# English

## What amertune adds to AMER

- **One executable per CPU family**: the launcher picks the one that fits your processor (table below).
- **First person**: adjustable aiming, three fields of view (on foot, aiming, in vehicles), camera cycling.
- **F12 counter**: real and shown frames, with "Smooth" when frames come at an even pace.
- **Dynamic detail distance** (from AURA): lowered below 25 real frames per second, raised again above 29.
- **Console instructions replaced on Intel CPUs** (from AURA): replaced once instead of faulting on every pass.
- **Fast decompression** through libdeflate (from PengVIn).
- **Vignette and depth of field removed** (from PengVIn).
- **Amertune Launcher**: a simple launcher, described below.

## Requirements

Same as AMER: Windows 10 or 11 64-bit, an RTX 20-series or newer or an RX 6000 or newer (6 GB of video memory at least), 16 GB of RAM with a pagefile on an SSD. Details in [AMER's README](docs/README-AMER.md).

## Setup

1. Download the latest archive from [Releases](https://github.com/41437y/amertune/releases) and extract it to an SSD.
2. Run **`AmertuneLauncher.exe`**. If Windows SmartScreen shows up (the executable is unsigned), click **More info → Run anyway**, or build it yourself (below).
3. Click **Browse…** and pick the game folder, the one holding `game_scarlett_master.exe`.
4. Set the options, then click **PLAY**. DLSS, FSR, Streamline and MFG Unlocker files download on the first launch: they are never shipped in the archive.

The first session compiles shaders, so it stutters at first. To compile them all before playing, use **Compile Shaders** once in `AmerLauncher.exe`, included in the archive.

## Amertune Launcher

| Setting | What it does |
|---|---|
| Game folder | Saved in `game-dir.txt` (shared with AmerLauncher). |
| Processor | Automatic, or a family of your choice. If that family's executable is missing, `bin\larp.exe` is used. |
| Version | Series S or Series X. |
| Upscaler | DLSS (NVIDIA cards), FSR or none, with quality (0.333 to native) and sharpening. |
| Frame generation | Off, x2, x3 or x4. On RTX 20 and 30 cards, x3 and x4 go through MFG Unlocker. |
| Intro | Skip it or not. |
| 6 GB lock | Tier A and a half-resolution UI, for 6 GB cards. |
| 8 GB lock | A 6400 MB budget and no textures kept in reserve, for 8 GB cards. |

The launcher closes as soon as the game window shows up. If the game stops before that, it stays open and shows the end of the log (`logs\play.log`).

### Launch shortcut

**Create a launch shortcut…** puts an **Amertune** shortcut on the desktop. It runs an `amertune-jouer.cmd` file made from your choices:

- **apps to close while playing**, picked from a list: web browsers, launchers (Steam, Epic, GOG, EA, Ubisoft…), Xbox Game Bar, the Xbox app, OneDrive, Windows Update, and more;
- **Discord**: its memory emptied every 30 seconds;
- **the "High performance" power plan**;
- **Microsoft Defender**: real-time protection off while playing;
- **skipping the intro**;
- **starting the game directly**, without opening the launcher.

Everything comes back when the game closes, except the power plan. Closing services needs administrator rights: Windows asks at launch. When it starts the game directly, the `.cmd` keeps the launcher's settings from when it was made: create it again after a change.

### Extra variables

For advanced users: each `NAME=value` line of an `amertune-env.ini` file beside the launcher is added at launch, after the launcher's own settings.

## Which CPU family?

The launcher detects it; the table is for picking it yourself.

| Executable | For |
|---|---|
| `larp-alderlake.exe` | Intel Core 12th, 13th and 14th gen |
| `larp-znver4.exe` | AMD Ryzen 7000 and newer (Zen 4, Zen 5) |
| `larp-x86-64-v4.exe` | Other CPUs with AVX-512 |
| `larp-x86-64-v3.exe` | CPUs with AVX2: Intel 4th gen and newer, AMD Ryzen 1000 to 5000 |
| `larp-x86-64-v2.exe` | Everything else (generic build) |

An executable for a family your CPU does not support crashes at start: the launcher warns you first.

## Building

You need Rust (the version in `rust-toolchain.toml`) and Visual Studio's C++ build tools. From the repository folder, in PowerShell:

```powershell
.\tools\build-cpu-exes.ps1 -BinDir C:\path\to\amertune\bin
```

builds the five executables (a single family: `-Families znver4`), and

```powershell
.\launcher-tune\build-launcher.ps1
```

builds the launcher with the compiler that ships with Windows.

## License & credits

GNU GPL v3 or later, like AMER and larp. The source code is this repository. Full credits (larp, AMER, VODKA, AURA, PengVIn…) are in [CREDITS.md](CREDITS.md).
