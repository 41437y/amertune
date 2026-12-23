<div align="center">

# amertune

Fork d'[AMER](https://github.com/MorizBrasco/amer) par **41437** — exes taillés pour chaque famille de processeur et un lanceur léger.<br/>
AMER fork by **41437** — per-CPU builds and a lightweight launcher.

[Français](#français) | [English](#english) | [Crédits / Credits](CREDITS.md) | [GPL-3.0](LICENSE)

</div>

# Français

## Ce qu'amertune ajoute à AMER

- **Un exe par famille de processeur** : le lanceur choisit tout seul celui qui va à ton processeur (voir le tableau plus bas).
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
4. Règle les options, clique sur **Compiler les shaders** (le jeu reste caché et se ferme tout seul à la fin), puis sur **CRÉER UN RACCOURCI DE LANCEMENT** et lance le jeu avec ce raccourci. Si tu préfères passer par le lanceur à chaque fois, coche la case prévue : un bouton **Jouer** apparaît. Les fichiers DLSS, FSR, Streamline et MFG Unlocker se téléchargent d'eux-mêmes au premier lancement : ils ne sont jamais fournis dans l'archive.

Sans compilation préalable, la première partie saccade au début, le temps que les shaders se compilent ; ensuite tout reste en cache.

## Amertune Launcher

| Réglage | Rôle |
|---|---|
| Dossier du jeu | Enregistré dans `game-dir.txt`. |
| Processeur | Automatique, ou une famille au choix. Si l'exe de la famille manque, `bin\larp.exe` est utilisé. |
| Version | Series S ou Series X. |
| Mise à l'échelle | DLSS (cartes NVIDIA), FSR ou aucune, avec la qualité (de 0.333 à natif) et la netteté. |
| Génération d'images | Désactivée, x2, x3 ou x4. Sur RTX 20 et 30, x3 et x4 passent par MFG Unlocker. |
| Intro | La passer ou non. |
| Verrou 6 Go | Tier A et interface en demi-résolution, pour les cartes de 6 Go. |
| Verrou 8 Go | Budget de 6400 Mo et aucune texture gardée en réserve, pour les cartes de 8 Go. |

Au démarrage, le lanceur vérifie s'il existe une nouvelle version sur GitHub et propose de l'installer en un clic : tes réglages, tes sauvegardes et ton raccourci sont conservés.

Le lanceur se ferme dès que la fenêtre du jeu apparaît. Si le jeu s'arrête avant, il reste ouvert et affiche la fin du journal (`logs\play.log`).

### Raccourci de lancement

**Créer un raccourci de lancement…** pose un raccourci **Amertune** sur le Bureau. Il lance un fichier `amertune-jouer.cmd` fait d'après tes choix :

- **les applis à fermer pendant la partie**, choisies dans une liste : navigateurs, launchers (Steam, Epic, GOG, EA, Ubisoft…), Xbox Game Bar, application Xbox, OneDrive, Windows Update, et d'autres ;
- **Discord** : optimisation de son usage RAM ;
- **le plan d'alimentation « Performances élevées »** ;
- **passer l'intro** ;
- **lancer le jeu directement**, sans ouvrir le lanceur.

Tout est rétabli à la fermeture du jeu, sauf le plan d'alimentation. Fermer des services demande les droits administrateur : Windows les demande au lancement. En lancement direct, le `.cmd` garde les réglages du lanceur au moment de sa création : recrée-le après un changement.

### Variables en plus

Pour les utilisateurs avancés : chaque ligne `NOM=valeur` d'un fichier `amertune-env.ini`, à côté du lanceur, est ajoutée au lancement, après les réglages du lanceur.

Quelques lignes utiles :

- `LARP_DENSITY=auto` : la foule et la circulation baissent doucement (jusqu'à 75 %, sans toucher aux voitures garées) quand le processeur n'arrive plus à suivre, puis remontent (jusqu'à 100 %). `LARP_DENSITY_TARGET_FPS=30` règle la cible, en vraies images par seconde avant la génération d'images. `LARP_DENSITY=0.8` fixe la densité à 80 %.
- `LARP_SHADER_REPLACE=0` : sans les shaders de remplacement d'AMER. À essayer sur une carte AMD si le jeu plante au lancement dans `amdxc64.dll`.
- `LARP_ACHIEVEMENTS=0` : sans les succès hors ligne. `LARP_EXIT_GAME=0` : le « Quitter » du menu pause redevient celui du jeu.
- `LARP_PROFILES=0` : sans les profils de sauvegarde, toujours la partie du premier.

## Nouveautés de la 1.4.0

- **5 profils de sauvegarde, à choisir dès l'écran d'accueil.** Chaque profil a sa propre partie et ses propres succès, avec son avatar, son nom et sa progression dans l'histoire. La partie existante est dans le premier profil. Y (Triangle), F ou Tab pour choisir, ou un simple clic ; double-clic pour lancer directement. X (Carré), F2 ou clic droit pour renommer. Le jeu s'ouvre ensuite sur le dernier profil utilisé.
- **Frame generation FSR : plus de traînée derrière le véhicule.** En voiture et en bateau, l'image reste nette autour du véhicule, dans les trois caméras.
- **Jumelles et lunettes de visée fluides.** La fréquence d'images reste stable pendant un zoom. Les objets lointains y sont un peu moins détaillés.
- **Cartes AMD : la compilation des shaders n'est plus redemandée à chaque lancement.**
- **Launcher : l'option qui coupait Microsoft Defender est retirée.** Si elle était cochée, recréer le raccourci depuis le launcher pour que Defender reste actif.

Mise à jour : décompresser par-dessus l'installation existante, les sauvegardes sont conservées. Dans un nouveau dossier, copier l'ancien dossier `data` pour les retrouver. Pas de recompilation des shaders depuis la 1.3.0.

## Nouveautés de la 1.3.0

**Performances et fluidité**
- **Moins de saccades pendant le jeu**, et des shaders qui se préparent plus vite (traducteur de shaders d'AMER 6.0, exe optimisé PGO : environ 7,5 % de CPU en moins pendant la traduction, mesuré sur un i5-12400F).
- **Frame gen plus stable en ville**, avec nettement moins de décrochages quand la carte graphique est chargée (`LARP_SL_FG_GRACE=16`).
- **Meilleure gestion de la mémoire** sur les cartes de 11 Go, et un garde-fou mémoire pour les cartes AMD et Intel (AMER 6.0, pascalvodka).

**Monde et image**
- **Les voitures proches ne disparaissent plus** : la distance des détails ne baisse que par paliers, quand le jeu passe sous 23 puis 21 images/s, et jamais sous 0.5.
- **Ombres des phares sans anneaux**, et lampes lointaines correctement affichées (lmb 0.8).
- **Plus de reflets arc-en-ciel** sur les vitres des voitures (AMER 6.0).

**Nouveautés**
- **Statut Discord** : le jeu, la mission en cours, le pourcentage de progression et le temps de session. Actif d'office avec le lanceur, dès que Discord est ouvert.
- **Nouveau logo.**

**À faire après la mise à jour**
- **Recompiler les shaders une fois** : le lanceur le propose automatiquement.

## Nouveautés de la 1.2.0

- **Moins de saccades en roulant sur les cartes de 8 Go** : les textures en streaming peuvent occuper jusqu'à 6800 Mo de la carte au lieu de 6400. Sur une RTX 3060 8 Go dans les rues les plus chargées, les refus de chargement par minute sont passés d'environ 51 000 à 3 000 au pire, sans débordement vers la mémoire du PC. `LARP_STREAM_CAP_MB` permet de baisser la valeur (`0` remet 6400).
- **Plus de carrés noirs dans l'ombre du soleil** (GimzzyLarp #112, d'après Whiskey de frizzynero, par VODKA). **Recompile les shaders une fois** depuis le lanceur.
- **Mémoire de la carte réservée au jeu** sur les cartes de moins de 10 Go, et une marge gardée dans la mémoire du PC (GimzzyLarp #155, d'après Palmline).
- **Moins de plantages de script** : une lecture dans une référence vide d'un script donne 0 au lieu d'arrêter le jeu (AURA v17).
- **La distance de détail dynamique ne descend plus sous 0.5** : l'image reste plus nette quand les images par seconde baissent.
- **Lanceur** : nouveau bouton **VÉRIFIER MON PC**, qui contrôle la configuration et le tas de shaders NVIDIA de chaque exe et propose de le corriger. L'avertissement sur Defender précise que le raccourci sera aussi traité comme un virus.
- **Tous les réglages intégrés nativement au jeu** : l'écran Paramètres du jeu contient désormais l'ensemble des réglages d'amertune, à la manette comme à la souris : une intégration native qui supprime le besoin de passer par un second menu (le menu F10 reste disponible). Les changements s'appliquent tout de suite quand c'est possible. Affichage, Commandes et HUD complètent les onglets du jeu ; Mise à l'échelle, Première personne, Mémoire, Images et EXPERIMENTAL arrivent en nouveaux onglets. Repris de Native Settings de rdtg. `LARP_NATIVE_SETTINGS=0` le retire.

## Nouveautés de la 1.1.1

- **Visée précise en première personne rétablie** quand on passe en première personne par le cycle des caméras (bouton Affichage) : la visée Ironsight / Remember ne s'activait plus qu'avec l'option forcée.
- L'option « Vue à la première personne » s'appelle désormais **« Première personne forcée »**.
- **Lanceur** : demande de recompiler les shaders quand le pack de shaders a changé, et une compilation terminée n'est plus signalée à tort comme un échec.
- **Corrections d'image reprises de VODKA 0.9** : plus de points noirs qui clignotent sur la route mouillée sous les phares, plus de fenêtres d'immeubles lointaines blanches ou clignotantes la nuit, plus de moiré sur les vêtements, les grillages et les ponts (`LARP_SECONDARY_BIAS=1` le remet), ombres des lampes et des phares mieux dosées, couleur des reflets corrigée.
- **Pack de shaders mis à jour** (trois shaders) : le lanceur demande de recompiler les shaders une fois.

## Nouveautés de la 1.1.0

- **Support des cartes AMD** : le garde-fou du compilateur de shaders (repris de VODKA 0.8.0) empêche les plantages dans `amdxc64.dll`. Au premier lancement du nouveau lanceur, une carte AMD voit son ancien cache de shaders effacé une seule fois ; il suffit ensuite de recompiler les shaders. Rien ne change sur NVIDIA et Intel.
- **Compilation des shaders depuis le lanceur**, sans avoir le jeu sous les yeux : il tourne caché et se ferme tout seul. Le lanceur indique où en est le cache.
- **Le raccourci de lancement devient le bouton principal** du lanceur ; le bouton Jouer s'affiche si l'on coche « je passe par le lanceur à chaque fois ».
- **Onglet Première personne** dans le menu F10, rangé en Caméra, Gameplay et Image.
- **Caméra de conduite** en première personne (fp-drivecam de reqlay), **cycle des caméras** amélioré et activé par défaut, **appels nets** (le décor reste net pendant un appel) et **exposition en véhicule** (repris de Villain-FPS).
- **Frame gen plus stable** : quelques images sans données ne la coupent plus, ce qui supprime une source de saccades.
- Le menu F10 s'appelle désormais **AMERTUNE TUNING**.

## Nouveautés de la 1.0.6

- **Frame gen plus régulière sur RTX 20 et 30** (reprise de VODKA 0.8.0) : avec la génération d'images DLSS en x3 ou x4 via MFG Unlocker, le jeu ne fait plus l'attente Reflex avant chaque image, qui bloquait le processeur et rendait le rythme irrégulier. `LARP_SL_REFLEX_SLEEP=1` la remet.
- **Nouvelles notifications de succès** : une pastille rose et violette qui s'ouvre depuis un disque à trophée de la couleur du succès, puis se referme.
- **Un nouveau son de succès**, propre à amertune. Ton propre son : un fichier `achievement-sound.wav` (WAV PCM 16 bits, moins de 4 Mo) dans `data\7952987A\` le remplace.

## Nouveautés de la 1.0.4

- **Succès hors ligne** : enregistrés dans `achievements.json`, avec une notification en bas de l'écran.
- **Quitter le jeu** depuis le menu pause.
- **Densité automatique** de la foule et de la circulation (`LARP_DENSITY=auto`, voir plus haut).
- **Longues parties** : les textures gardées en réserve sont libérées quand la mémoire vidéo dépasse sa limite, au lieu de rester bloquées au-dessus.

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
4. Set the options, click **Compile shaders** (the game stays hidden and closes by itself when done), then **CREATE A LAUNCH SHORTCUT** and start the game from that shortcut. If you would rather go through the launcher every time, tick the box for it: a **Play** button shows up. DLSS, FSR, Streamline and MFG Unlocker files download on the first launch: they are never shipped in the archive.

Without compiling first, the first session stutters at the start while shaders compile; after that they stay cached.

## Amertune Launcher

| Setting | What it does |
|---|---|
| Game folder | Saved in `game-dir.txt`. |
| Processor | Automatic, or a family of your choice. If that family's executable is missing, `bin\larp.exe` is used. |
| Version | Series S or Series X. |
| Upscaler | DLSS (NVIDIA cards), FSR or none, with quality (0.333 to native) and sharpening. |
| Frame generation | Off, x2, x3 or x4. On RTX 20 and 30 cards, x3 and x4 go through MFG Unlocker. |
| Intro | Skip it or not. |
| 6 GB lock | Tier A and a half-resolution UI, for 6 GB cards. |
| 8 GB lock | A 6400 MB budget and no textures kept in reserve, for 8 GB cards. |

On start, the launcher checks GitHub for a new version and offers to install it in one click: your settings, saves and shortcut are kept.

The launcher closes as soon as the game window shows up. If the game stops before that, it stays open and shows the end of the log (`logs\play.log`).

### Launch shortcut

**Create a launch shortcut…** puts an **Amertune** shortcut on the desktop. It runs an `amertune-jouer.cmd` file made from your choices:

- **apps to close while playing**, picked from a list: web browsers, launchers (Steam, Epic, GOG, EA, Ubisoft…), Xbox Game Bar, the Xbox app, OneDrive, Windows Update, and more;
- **Discord**: RAM usage optimisation;
- **the "High performance" power plan**;
- **skipping the intro**;
- **starting the game directly**, without opening the launcher.

Everything comes back when the game closes, except the power plan. Closing services needs administrator rights: Windows asks at launch. When it starts the game directly, the `.cmd` keeps the launcher's settings from when it was made: create it again after a change.

### Extra variables

For advanced users: each `NAME=value` line of an `amertune-env.ini` file beside the launcher is added at launch, after the launcher's own settings.

A few useful lines:

- `LARP_DENSITY=auto`: crowds and traffic thin out slowly (down to 75 %, parked cars untouched) when the CPU cannot keep up, then come back (up to 100 %). `LARP_DENSITY_TARGET_FPS=30` sets the target, in real frames per second before frame generation. `LARP_DENSITY=0.8` holds the density at 80 %.
- `LARP_SHADER_REPLACE=0`: without AMER's replacement shaders. Worth a try on an AMD card if the game crashes at launch in `amdxc64.dll`.
- `LARP_ACHIEVEMENTS=0`: no offline achievements. `LARP_EXIT_GAME=0`: the pause menu's Exit goes back to the game's own.
- `LARP_PROFILES=0`: no save profiles, always the first one's game.

## What's new in 1.4.0

- **5 save profiles, picked right on the title screen.** Each profile has its own game and its own achievements, with its picture, its name and its story progress. The existing game is in the first profile. Y (Triangle), F or Tab to choose, or just a click; double click to start right away. X (Square), F2 or right click to rename. The game then opens on the last profile used.
- **FSR frame generation: no more smear behind the vehicle.** In cars and boats, the picture stays sharp around the vehicle, in all three cameras.
- **Smooth binoculars and scopes.** The frame rate stays steady while zoomed. Distant objects are slightly less detailed there.
- **AMD cards: shader compilation is no longer asked for again at every launch.**
- **Launcher: the option that turned off Microsoft Defender is removed.** If it was ticked, recreate the shortcut from the launcher so Defender stays on.

Updating: extract over the existing install, saves are kept. In a new folder, copy the old `data` folder to get them back. No shader recompile needed from 1.3.0.

## What's new in 1.3.0

**Performance and smoothness**
- **Fewer hitches while playing**, and shaders prepared faster (AMER 6.0's shader translator, PGO-optimised exe: about 7.5 % less CPU while translating, measured on an i5-12400F).
- **Steadier frame generation in town**, with far fewer drop-outs when the graphics card is busy (`LARP_SL_FG_GRACE=16`).
- **Better memory handling** on 11 GB cards, and a memory guard for AMD and Intel cards (AMER 6.0, pascalvodka).

**World and picture**
- **Nearby cars no longer vanish**: the detail distance only drops in steps, when the game falls under 23 then 21 fps, and never under 0.5.
- **Headlight shadows without rings**, and far lamps shown correctly (lmb 0.8).
- **No more rainbow reflections** on car windows (AMER 6.0).

**New**
- **Discord status**: the game, the mission in progress, the story completion and the session time. On by default with the launcher, whenever Discord is running.
- **New logo.**

**After updating**
- **Compile the shaders once more**: the launcher offers it by itself.

## What's new in 1.2.0

- **Fewer hitches while driving on 8 GB cards**: streamed textures may use up to 6800 MB of the card instead of 6400. On an RTX 3060 8 GB in the busiest streets, refused loads per minute went from about 51,000 to 3,000 at worst, with no spill into the PC's memory. `LARP_STREAM_CAP_MB` lowers it (`0` brings back 6400).
- **No more black squares in the sun's shadow** (GimzzyLarp #112, after frizzynero's Whiskey, by way of VODKA). **Compile the shaders once more** from the launcher.
- **Card memory reserved for the game** on cards under 10 GB, and room kept free in the PC's memory (GimzzyLarp #155, after Palmline).
- **Fewer script crashes**: a script reading through an empty reference gets 0 instead of ending the game (AURA v17).
- **Dynamic detail distance no longer drops under 0.5**: the picture stays sharper when the frame rate drops.
- **Launcher**: new **CHECK MY PC** button, which checks the requirements and each exe's NVIDIA shader heap and offers to fix it. The Defender warning now says the shortcut will be treated as a virus too.
- **Every setting built natively into the game**: the game's own Settings screen now holds all of amertune's settings, with a pad or a mouse: a native integration that removes the need for a second menu (the F10 menu is still there). Changes apply at once where they can. Display, Controls and HUD extend the game's tabs; Upscaling, First person, Memory, Frames and EXPERIMENTAL come as new tabs. From rdtg's Native Settings. `LARP_NATIVE_SETTINGS=0` leaves it out.

## What's new in 1.1.1

- **Precise first-person aim works again** when first person is reached through the camera cycle (View button): Ironsight / Remember aim only worked with the forced option.
- The "First-person view" option is now called **"Forced first person"**.
- **Launcher**: asks to compile the shaders again when the shader pack changed, and a finished compile is no longer reported as a failure.
- **Picture fixes from VODKA 0.9**: no more dark speckles flashing on wet roads under headlights, no more distant building windows stuck white or flashing at night, no more moiré on clothing, fences and bridges (`LARP_SECONDARY_BIAS=1` brings the old bias back), better-weighted local shadows from lamps and headlights, corrected reflection colour.
- **Shader pack updated** (three shaders): the launcher asks to compile the shaders once.

## What's new in 1.1.0

- **AMD card support**: the shader compiler guard (from VODKA 0.8.0) stops crashes in `amdxc64.dll`. On its first start, the new launcher clears an AMD card's old shader cache once; just compile the shaders again afterwards. Nothing changes on NVIDIA and Intel.
- **Compile shaders from the launcher** without watching the game: it runs hidden and closes by itself. The launcher shows how far along the cache is.
- **The launch shortcut is now the launcher's main button**; the Play button shows when "I'll go through the launcher every time" is ticked.
- **First person tab** in the F10 menu, split into Camera, Gameplay and Picture.
- **First-person driving camera** (reqlay's fp-drivecam), a better **camera cycle**, on by default, **phone focus** (the scene stays sharp during a call) and **vehicle exposure** (from Villain-FPS).
- **Steadier frame generation**: a few frames without data no longer switch it off, which removes a source of stutter.
- The F10 menu is now called **AMERTUNE TUNING**.

## What's new in 1.0.6

- **Steadier frame generation on RTX 20 and 30** (from VODKA 0.8.0): with DLSS frame generation at 3x or 4x through MFG Unlocker, the game no longer waits on Reflex before each frame, which held the processor and made the pace uneven. `LARP_SL_REFLEX_SLEEP=1` brings the wait back.
- **New achievement notices**: a pink and violet pill that opens out from a trophy disc in the achievement's colour, then closes back.
- **A new achievement sound**, amertune's own. Your own sound: an `achievement-sound.wav` file (16-bit PCM WAV, under 4 MB) in `data\7952987A\` replaces it.

## What's new in 1.0.4

- **Offline achievements**: saved in `achievements.json`, with a notice at the bottom of the screen.
- **Exit the game** from the pause menu.
- **Automatic crowd and traffic density** (`LARP_DENSITY=auto`, see above).
- **Long sessions**: kept textures are released when video memory goes over its limit, instead of staying stuck above it.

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
