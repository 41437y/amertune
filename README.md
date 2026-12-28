<div align="center">

# amertune

amertune est pensé pour les configurations modestes : plus d'images par seconde, moins de saccades, et le confort d'une vraie édition PC, sans toucher à la qualité d'image.<br/>
amertune is built for modest PCs: more frames per second, fewer stutters and the comfort of a real PC edition, without lowering image quality.

[Français](#français) | [English](#english) | [Historique / Changelog](CHANGELOG.md) | [Crédits / Credits](CREDITS.md) | [GPL-3.0](LICENSE)

</div>

# Français

## Ce que le joueur y gagne

**Deux modes de jeu, au choix dans le launcher**
- **Classique** : pour toutes les cartes prises en charge. C'est le choix par défaut.
- **Natif (expérimental)** : le jeu devient un programme Windows, préparé une seule fois sur le PC. Pour les cartes NVIDIA RTX de 8 Go ou plus. Voir [Mode natif](#mode-natif-expérimental).
- **Les profils et les sauvegardes sont les mêmes dans les deux modes.**

**Fluidité**
- **Un exe optimisé pour chaque famille de processeur**, choisi automatiquement par le launcher, et compilé avec PGO, une optimisation guidée par une vraie partie.
- **Moins de saccades** : traducteur de shaders d'AMER 6.0, décompression rapide (PengVIn), instructions console remplacées une fois pour toutes sur Intel (AURA).
- **Frame generation plus stable**, en ville comme après une saccade, et sans traînée derrière le véhicule avec FSR.
- **Distance de détail dynamique** : elle ne baisse que si le jeu passe sous 23 images réelles par seconde, par paliers, et jamais sous 0.5 (AURA).
- **Jumelles et lunettes de visée fluides** : le détail lointain est allégé pendant le zoom seulement.
- **Mémoire vidéo mieux tenue** sur les cartes de 6, 8 et 11 Go, y compris lors des longues parties.

**Confort**
- **5 profils de sauvegarde** dès l'écran d'accueil, chacun avec sa partie, ses succès, son avatar et sa progression.
- Pour changer les portraits des profils : remplacer les images du dossier `profils`, créé à côté du launcher au démarrage du jeu, en gardant leur numéro de 1 à 5 (png, jpg, jpeg ou bmp, 320 x 320 conseillé, 20 Mo au plus). Image supprimée : le portrait d'origine revient.
- **Sa propre musique à la radio du jeu** : une station « Ma musique » s'ajoute à la roue des radios, sans en remplacer aucune, avec le titre et l'artiste affichés. Il suffit de déposer des morceaux (mp3, m4a, flac, wav, aac) dans le dossier `Ma musique`, à côté du launcher (idée : Spotify Radio Bridge).
- **Tous les réglages dans le menu Paramètres du jeu**, à la manette comme à la souris (Native Settings de rdtg). Le menu F10 reste disponible.
- **Toutes les touches du clavier et de la souris au choix**, dans une page du même menu : à pied, en véhicule, en avion, en hélicoptère et dans les menus.
- **Vue à la première personne**, à pied comme au volant, avec la visée précise : elle s'ajoute au cycle des caméras et se règle dans son propre onglet (caméra de conduite de reqlay, Villain-FPS).
- **Succès hors ligne**, avec leurs notifications et leur son.
- **Quitter le jeu depuis le menu pause.**
- **Pause et son coupé avec Alt+Tab** : activé par défaut, modifiable dans F10 (Affichage).
- **Statut Discord** : la mission en cours, la progression et le temps de jeu.
- **Compteur F12** : images réelles et affichées, avec « Smooth » quand le rythme est régulier.

**Image**
- **Corrections reprises d'autres projets** : plus de carrés noirs dans l'ombre du soleil, d'anneaux dans l'ombre des phares, de reflets arc-en-ciel sur les vitres, de fenêtres lointaines qui clignotent la nuit (GimzzyLarp, lmb, AMER 6.0, VODKA).
- **Vignettage et flou de profondeur retirés** (PengVIn).

**Amertune Launcher**
- **Un conseiller en performances** : il essaie jusqu'à 5 réglages et trouve la plus belle image possible à 60 images par seconde fluides. Un clic applique le réglage conseillé, ou un autre des réglages testés.
- **Un test de performance** : la même minute de jeu, rejouée à l'identique, pour comparer Series S et Series X sur son PC.
- **Un raccourci de jeu sur mesure** : chaque élément de Windows qui prend des ressources (navigateurs, autres launchers, Xbox Game Bar, OneDrive, Windows Update…) peut être coupé pendant la partie, au choix, puis tout revient à la fermeture du jeu. De quoi libérer de la mémoire et du processeur sur les configurations modestes.
- Installation et compilation des shaders en quelques clics, mises à jour proposées automatiquement, et bouton **VÉRIFIER MON PC** pour contrôler la configuration.
- Les fichiers DLSS, FSR, Streamline et MFG Unlocker sont téléchargés au premier lancement : aucun n'est fourni dans l'archive.
- Quand MFG Unlocker est actif (surtout sur RTX 20 et 30), la touche Inser ouvre et ferme son panneau en jeu (Retour arrière avant la 1.5.2 ; une touche choisie dans son panneau reste la vôtre). Tant qu'il est ouvert, le clavier ne commande plus le jeu.

## Configuration requise

La même qu'AMER : Windows 10 ou 11 64 bits, une carte RTX 20 ou plus récente ou une RX 6000 ou plus récente (6 Go de mémoire vidéo au minimum), 16 Go de mémoire vive avec un fichier d'échange sur SSD. Les détails sont dans le [README d'AMER](docs/README-AMER.md).

Le mode natif demande en plus une carte NVIDIA RTX de 8 Go ou plus, Resizable BAR activé et 10,5 Go libres pour sa préparation.

## Installation

1. Télécharger la dernière archive depuis la page [Releases](https://github.com/41437y/amertune/releases) et l'extraire sur un SSD.
2. Lancer **`AmertuneLauncher.exe`**. Si Windows SmartScreen s'affiche (l'exe n'est pas signé) : **Informations complémentaires → Exécuter quand même**.
3. **Parcourir…** : choisir le dossier du jeu, celui qui contient `game_scarlett_master.exe`.
4. Régler les options, cliquer sur **Compiler les shaders** (le jeu reste caché et se ferme seul à la fin), puis sur **CRÉER UN RACCOURCI DE LANCEMENT**, et jouer avec ce raccourci.

**Mise à jour** : décompresser la nouvelle archive par-dessus l'installation existante, les sauvegardes et réglages sont conservés. Ouvrir ensuite le launcher une fois, même pour jouer par le raccourci. Dans un nouveau dossier, copier l'ancien dossier `data`.

## Mode natif (expérimental)

1. Dans le bloc **MODE DE JEU** du launcher, cliquer sur **Préparer le natif**. Environ 45 minutes sur le PC d'essai (RTX 3060 8 Go, i5-12400F), une seule fois. La préparation peut être arrêtée et reprise.
2. Une fois « Natif prêt » affiché, choisir **Natif (expérimental)**.
3. Refaire le raccourci de lancement, s'il date d'une version plus ancienne.

- **Tout est fabriqué sur le PC à partir des fichiers du jeu du joueur** : l'archive ne contient aucun fichier du jeu. Le bouton **Nettoyer** efface ce qui a été préparé, sans toucher aux sauvegardes.
- **Si le natif ne démarre pas, le jeu se lance en classique.** Après deux départs ratés de suite, le launcher revient au mode classique.
- **Expérimental** : il n'a été essayé que sur une RTX 3060 de 8 Go, avec 16 Go de RAM, sous Windows 11. Le pilote NVIDIA peut encore le fermer en pleine partie. En cas de souci, repasser en classique.
- **Cartes de 6 Go** : le natif y est refusé, sauf si la case « Essayer quand même » est cochée. De grosses saccades ou une fermeture du jeu sont alors possibles.
- Une mise à jour d'amertune ou du pilote graphique peut demander de refaire une partie de la préparation. Le launcher le dit.

## Amertune Launcher

| Réglage | Rôle |
|---|---|
| Mode de jeu | Classique ou Natif (expérimental). |
| Dossier du jeu | Enregistré dans `game-dir.txt`. |
| Processeur | Automatique, ou une famille au choix. Si l'exe de la famille manque, `bin\larp.exe` est utilisé. |
| Version | Series S ou Series X. |
| Mise à l'échelle | DLSS (cartes NVIDIA), FSR ou aucune, avec la qualité (de 0.333 à natif) et la netteté. |
| Génération d'images | Désactivée, x2, x3 ou x4. Sur RTX 20 et 30, x3 et x4 passent par MFG Unlocker. |
| Intro | La passer ou non. |
| Verrou 6 Go | Tier A et interface en demi-résolution, pour les cartes de 6 Go. |
| Verrou 8 Go | Budget de mémoire adapté aux cartes de 8 Go. |

Le launcher se ferme dès que la fenêtre du jeu apparaît. Si le jeu s'arrête avant, il reste ouvert et affiche la fin du journal (`logs\play.log`).

### Benchmark

Le bouton **BENCHMARK** propose deux tests, à lancer une fois les shaders compilés :

| Test | Rôle | Durée |
|---|---|---|
| Test de performance | Mesure les versions Series S et Series X avec les réglages du launcher. | Environ 7 minutes |
| Conseiller en performances | Cherche le meilleur réglage pour 60 images par seconde fluides, frame generation comprise, en Series S, avec DLSS sur NVIDIA et FSR sur les autres cartes. | 20 minutes au plus |

Le jeu se lance, joue une séquence enregistrée et se ferme tout seul. Manette, clavier et souris y sont bloqués pendant le test ; Alt+F4 l'arrête. Le benchmark a sa propre partie, les sauvegardes du joueur ne sont pas utilisées. La première fois, puis après chaque compilation des shaders ou changement de pilote, une passe de préparation d'environ 4 minutes s'ajoute avant la mesure. Un passage perturbé (jeu figé, shader en attente, autre fenêtre devant) est refait. Le résultat peut être copié pour être partagé. Moins de 5 % d'écart entre deux mesures ne permet pas de conclure.

### Raccourci de lancement

**Créer un raccourci de lancement…** pose un raccourci **Amertune** sur le Bureau. Selon les choix faits, il peut :

- fermer des applis pendant la partie (navigateurs, launchers Steam, Epic, GOG, EA, Ubisoft…, Xbox Game Bar, OneDrive, Windows Update, et d'autres) ;
- réduire l'usage mémoire de Discord ;
- activer le plan d'alimentation « Performances élevées » ;
- passer l'intro et lancer le jeu directement.

Tout est rétabli à la fermeture du jeu, sauf le plan d'alimentation. Le raccourci garde les réglages du launcher au moment de sa création : le recréer après un changement.

### Variables en plus

Pour les utilisateurs avancés : chaque ligne `NOM=valeur` d'un fichier `amertune-env.ini`, à côté du launcher, est ajoutée au lancement. La liste complète est dans [docs/environment-variables.md](docs/environment-variables.md). Quelques lignes utiles :

- `LARP_DENSITY=auto` : la foule et la circulation baissent doucement (jusqu'à 75 %, sans toucher aux voitures garées) quand le processeur ne suit plus.
- `LARP_RADIO=0` : sans la station « Ma musique ». `LARP_PROFILES=0` : sans les profils de sauvegarde. `LARP_ACHIEVEMENTS=0` : sans les succès. `LARP_EXIT_GAME=0` : le « Quitter » du menu pause d'origine. `LARP_PAUSE_AWAY=0` : sans la pause avec Alt+Tab.

## En cas de plantage avec une carte NVIDIA

En cas de plantage avec une carte NVIDIA, le pilote 617.42 et la génération d'images en x2 sont conseillés. Si tout va bien, il n'y a rien à changer.

## Quelle famille de processeur ?

Le launcher la détecte ; le tableau sert pour la choisir soi-même.

| Exe | Pour |
|---|---|
| `larp-alderlake.exe` | Intel Core 12e, 13e et 14e génération |
| `larp-znver4.exe` | AMD Ryzen 7000 et plus récents (Zen 4, Zen 5) |
| `larp-x86-64-v4.exe` | Autres processeurs avec AVX-512 |
| `larp-x86-64-v3.exe` | Processeurs avec AVX2 : Intel 4e génération et plus, AMD Ryzen 1000 à 5000 |
| `larp-x86-64-v2.exe` | Tous les autres (version générique) |

Un exe d'une famille que le processeur ne connaît pas plante au démarrage : le launcher prévient avant.

## Compiler soi-même

Il faut Rust (la version de `rust-toolchain.toml`) et les outils de compilation C++ de Visual Studio. Depuis le dossier du dépôt, dans PowerShell :

```powershell
.\tools\build-cpu-exes.ps1 -BinDir C:\chemin\vers\amertune\bin
```

compile les cinq exes (une seule famille : `-Families znver4`), et

```powershell
.\launcher-tune\build-launcher.ps1
```

compile le launcher avec le compilateur fourni avec Windows.

## Licence et crédits

GNU GPL v3 ou ultérieure, comme AMER et larp. Le code source est ce dépôt ; celui du mode natif est dans la [branche `native` de ce dépôt](https://github.com/41437y/amertune/tree/native). Les crédits complets (larp, AMER, VODKA, AURA, PengVIn, GimzzyLarp, lmb, rdtg…) sont dans [CREDITS.md](CREDITS.md), et ceux du mode natif (Tequila, Hustler, Darner…) dans [ATTRIBUTION-native.md](ATTRIBUTION-native.md). Les nouveautés de chaque version sont dans [CHANGELOG.md](CHANGELOG.md).

---

# English

## What players get

**Two ways to play, chosen in the launcher**
- **Classic**: for every supported card. This is the default.
- **Native (experimental)**: the game becomes a Windows program, prepared once on the PC. For NVIDIA RTX cards with 8 GB or more. See [Native mode](#native-mode-experimental).
- **Profiles and saves are the same in both modes.**

**Smoothness**
- **An executable tuned for each CPU family**, picked automatically by the launcher and built with PGO, an optimization guided by a real play session.
- **Fewer stutters**: AMER 6.0's shader translator, fast decompression (PengVIn), console instructions replaced once and for all on Intel (AURA).
- **Steadier frame generation**, in town and after a stutter, with no smear behind the vehicle on FSR.
- **Dynamic detail distance**: lowered only when the game drops below 23 real frames per second, in steps, and never below 0.5 (AURA).
- **Smooth binoculars and scopes**: distant detail is lightened during the zoom only.
- **Better video memory handling** on 6, 8 and 11 GB cards, long sessions included.

**Comfort**
- **5 save profiles** right on the title screen, each with its own game, achievements, avatar and progress.
- To change the profile portraits: replace the pictures in the `profiles` folder, created next to the launcher when the game starts, and keep their numbers from 1 to 5 (png, jpg, jpeg or bmp, 320 x 320 recommended, 20 MB at most). Picture deleted: the original portrait comes back.
- **Their own music on the game's radio**: a "My music" station joins the radio wheel and replaces none, with the title and artist shown. Just drop songs (mp3, m4a, flac, wav, aac) in the `My music` folder, next to the launcher (idea: Spotify Radio Bridge).
- **Every setting in the game's own Settings menu**, with a controller or a mouse (rdtg's Native Settings). The F10 menu is still there.
- **Every keyboard and mouse key can be changed**, on a page of the same menu: on foot, in vehicles, planes and helicopters, and in menus.
- **First-person view**, on foot and at the wheel, with precise aiming: it joins the camera cycle and has its own settings tab (reqlay's driving camera, Villain-FPS).
- **Offline achievements**, with their notifications and sound.
- **Quit the game from the pause menu.**
- **Pause and mute with Alt+Tab**: on by default, can be changed in F10 (Display).
- **Discord status**: current mission, progress and play time.
- **F12 counter**: real and shown frames, with "Smooth" when the pace is even.

**Image**
- **Fixes taken from other projects**: no more black squares in sun shadows, rings in headlight shadows, rainbow car windows, or distant windows flickering at night (GimzzyLarp, lmb, AMER 6.0, VODKA).
- **Vignette and depth of field removed** (PengVIn).

**Amertune Launcher**
- **A performance advisor**: it tries up to 5 settings and finds the best picture that still gives a smooth 60 frames per second. One click applies the recommended settings, or any other it tested.
- **A performance test**: the same minute of play, replayed identically, to compare Series S and Series X on one's own PC.
- **A tailored game shortcut**: every part of Windows that takes resources (browsers, other launchers, Xbox Game Bar, OneDrive, Windows Update…) can be turned off for the session, one by one, and everything comes back when the game closes. It frees memory and CPU on modest PCs.
- Setup and shader compilation in a few clicks, automatic update prompts, and a **CHECK MY PC** button to check the setup.
- DLSS, FSR, Streamline and MFG Unlocker files are downloaded on first launch: none ships in the archive.
- When MFG Unlocker is active (mostly on RTX 20 and 30), Insert opens and closes its panel in game (Backspace before 1.5.2; a key chosen in its panel stays yours). While it is open, the keyboard does not control the game.

## Requirements

Same as AMER: Windows 10 or 11 64-bit, an RTX 20-series or newer or an RX 6000 or newer (6 GB of video memory at least), 16 GB of RAM with a pagefile on an SSD. Details in [AMER's README](docs/README-AMER.md).

Native mode also needs an NVIDIA RTX card with 8 GB or more, Resizable BAR turned on and 10.5 GB of free space to prepare it.

## Setup

1. Download the latest archive from the [Releases](https://github.com/41437y/amertune/releases) page and extract it to an SSD.
2. Run **`AmertuneLauncher.exe`**. If Windows SmartScreen shows up (the exe is unsigned): **More info → Run anyway**.
3. **Browse…**: pick the game folder, the one that holds `game_scarlett_master.exe`.
4. Set the options, click **Compile shaders** (the game stays hidden and closes by itself when done), then **CREATE A LAUNCH SHORTCUT**, and play with that shortcut.

**Updating**: extract the new archive over the existing install; saves and settings are kept. Then open the launcher once, even to play from the shortcut. In a new folder, copy the old `data` folder over.

## Native mode (experimental)

1. In the launcher's **GAME MODE** box, click **Prepare native mode**. About 45 minutes on the test PC (RTX 3060 8 GB, i5-12400F), only once. It can be stopped and resumed.
2. Once "Native mode ready" shows, pick **Native (experimental)**.
3. Make the launch shortcut again if it comes from an older version.

- **Everything is made on the PC from the player's own game files**: the archive holds no game file. The **Clean up** button deletes what was prepared and leaves the saves alone.
- **If native mode does not start, the game starts in classic mode.** After two failed starts in a row, the launcher goes back to classic mode.
- **Experimental**: it has only been tried on an 8 GB RTX 3060 with 16 GB of RAM, on Windows 11. The NVIDIA driver can still close it in the middle of a game. If there is a problem, go back to classic.
- **6 GB cards**: native mode is refused there, unless the "Try anyway" box is ticked. Heavy stutter or a crash is then possible.
- An update of amertune or of the graphics driver may require part of the preparation to be done again. The launcher says so.

## Amertune Launcher

| Setting | What it does |
|---|---|
| Game mode | Classic or Native (experimental). |
| Game folder | Saved in `game-dir.txt`. |
| CPU | Automatic, or a chosen family. If that family's exe is missing, `bin\larp.exe` is used. |
| Version | Series S or Series X. |
| Upscaling | DLSS (NVIDIA cards), FSR or none, with quality (0.333 to native) and sharpness. |
| Frame generation | Off, x2, x3 or x4. On RTX 20 and 30, x3 and x4 go through MFG Unlocker. |
| Intro | Skip it or not. |
| 6 GB lock | Tier A and half-resolution UI, for 6 GB cards. |
| 8 GB lock | Memory budget suited to 8 GB cards. |

The launcher closes as soon as the game window appears. If the game stops before that, it stays open and shows the end of the log (`logs\play.log`).

### Benchmark

The **BENCHMARK** button offers two tests, to run once the shaders are compiled:

| Test | What it does | Time |
|---|---|---|
| Performance test | Measures the Series S and Series X versions with the launcher's settings. | About 7 minutes |
| Performance advisor | Looks for the best settings for a smooth 60 frames per second, frame generation included, in Series S, with DLSS on NVIDIA and FSR on other cards. | 20 minutes at most |

The game starts, plays a recorded sequence and closes by itself. Controller, keyboard and mouse are locked in it during the test; Alt+F4 stops it. The benchmark has its own save, the player's saves are not used. The first time, and after each shader compile or driver change, a preparation run of about 4 minutes comes before measuring. A disturbed run (game frozen, shader not ready, another window in front) is done again. The result can be copied to share it. A gap under 5% between two measurements allows no conclusion.

### Launch shortcut

**Create a launch shortcut…** puts an **Amertune** shortcut on the Desktop. Depending on the choices made, it can:

- close apps during the session (browsers, Steam, Epic, GOG, EA, Ubisoft… launchers, Xbox Game Bar, OneDrive, Windows Update and more);
- reduce Discord's memory use;
- switch to the "High performance" power plan;
- skip the intro and start the game directly.

Everything is restored when the game closes, except the power plan. The shortcut keeps the launcher settings from when it was made: recreate it after a change.

### Extra variables

For advanced users: each `NAME=value` line of an `amertune-env.ini` file next to the launcher is added at launch. The full list is in [docs/environment-variables.md](docs/environment-variables.md). A few useful lines:

- `LARP_DENSITY=auto`: crowds and traffic ease off gently (down to 75%, parked cars untouched) when the CPU can't keep up.
- `LARP_RADIO=0`: without the "My music" station. `LARP_PROFILES=0`: without save profiles. `LARP_ACHIEVEMENTS=0`: without achievements. `LARP_EXIT_GAME=0`: the pause menu's original "Quit". `LARP_PAUSE_AWAY=0`: without the pause on Alt+Tab.

## If the game crashes on an NVIDIA card

If the game crashes on an NVIDIA card, driver 617.42 and x2 frame generation are recommended. If everything works, there is nothing to change.

## Which CPU family?

The launcher detects it; the table is for choosing by hand.

| Exe | For |
|---|---|
| `larp-alderlake.exe` | Intel Core 12th, 13th and 14th gen |
| `larp-znver4.exe` | AMD Ryzen 7000 and newer (Zen 4, Zen 5) |
| `larp-x86-64-v4.exe` | Other CPUs with AVX-512 |
| `larp-x86-64-v3.exe` | CPUs with AVX2: Intel 4th gen and newer, AMD Ryzen 1000 to 5000 |
| `larp-x86-64-v2.exe` | Everything else (generic build) |

An exe for a family the CPU doesn't support crashes at startup: the launcher warns first.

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

GNU GPL v3 or later, like AMER and larp. The source code is this repository; native mode's is in [this repository's `native` branch](https://github.com/41437y/amertune/tree/native). Full credits (larp, AMER, VODKA, AURA, PengVIn, GimzzyLarp, lmb, rdtg…) are in [CREDITS.md](CREDITS.md), and those of native mode (Tequila, Hustler, Darner…) in [ATTRIBUTION-native.md](ATTRIBUTION-native.md). What changed in each version is in [CHANGELOG.md](CHANGELOG.md).
