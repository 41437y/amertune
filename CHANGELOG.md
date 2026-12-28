# Historique des versions / Changelog

[Français](#français) | [English](#english)

# Français

## 1.5.2

- **Clavier et souris plus complets, dans les deux modes** :
  - la souris sélectionne et valide dans tous les menus du jeu : pause, partie, réglages, carte ;
  - les touches 1 à 6 sortent directement une arme : mains nues, mêlée, armes de poing, outils, armes longues, puis les autres et les projectiles ;
  - la carte (M) et le changement de vue (V) ont chacun leur touche ;
  - sur un clavier AZERTY, les touches par défaut sont en ZQSD. Des touches déjà personnalisées ne changent pas ;
  - une touche déjà prise est échangée entre les deux actions, au lieu de servir deux fois ;
  - en mode classique, au choix « clavier et souris » du premier lancement, le jeu indique où changer ses touches.
- **Images plus régulières sur les cartes AMD, en mode classique.** Mesuré sur une RX 7800 XT : l'écart de temps entre deux images passe de 3,5 à 0,9 ms, pour un nombre d'images par seconde presque inchangé. Activé d'office sur AMD seulement.
- **Benchmark : le mode natif peut aussi être testé.** Le test de performance et le conseiller proposent le mode classique ou natif, et un nouveau test « Classique vs natif » compare les deux.
- **Le panneau de MFG Unlocker s'ouvre avec Inser**, et non plus avec Retour arrière, qui sert à revenir dans les menus. Une touche déjà choisie est conservée.
- **La touche F7 ne change plus la vue.** La première personne reste accessible par le bouton de caméra et le menu F10.
- **La page « Partie » du menu pause affiche la version d'Amertune.**
- **Mode natif plus régulier avec MFG Unlocker.** Sur le PC d'essai (RTX 3060, x3) : environ 7 % d'images en plus, et un rythme nettement plus régulier.
- **Mode natif un peu plus rapide avec les shaders de Tequila 0.8.1.** Environ 3 à 4 % d'images en plus sur le même PC, sans différence visible sur les images comparées.

**Mise à jour : décompresser par-dessus l'installation existante, dans le même dossier.** Les sauvegardes et les réglages sont conservés, et le mode classique ne recompile pas ses shaders depuis la 1.5.1. En mode natif, ouvrir ensuite le launcher une fois et cliquer sur « Mettre à jour » : une courte préparation est nécessaire. Si la première préparation n'était pas terminée, elle reprend où elle s'était arrêtée. Ne pas déplacer ni renommer le dossier : le mode natif devrait refaire toute sa préparation, parfois plus d'une demi-heure.

## 1.5.1

- **La visée précise en première personne vient dès une nouvelle partie**, sans relancer le jeu.
- **Les icônes de boutons sont au choix du joueur (mode classique) : clavier et souris, Xbox ou PlayStation.** Une fenêtre le demande une fois, au premier lancement. Le choix se change dans le menu F10 (Commandes), sans relancer le jeu. Auparavant, le jeu choisissait seul au démarrage, selon la manette branchée.
- **La souris agit d'elle-même dans les mini-jeux (mode classique)** : crochetage, vol de véhicule, coffre, pêche. Il fallait jusqu'ici maintenir Alt, qui marche toujours.
- **La radio « Ma musique » continue dans le véhicule** quand on en descend en le laissant en marche, et s'entend de moins en moins en s'éloignant.
- **Les journaux des 10 dernières parties sont gardés dans chaque mode**, avec leur date, dans le dossier `logs`. Le mode natif n'en gardait qu'un. Les plus vieux sont effacés au-delà de 100 Mo.

Mise à jour : les sauvegardes et les réglages sont conservés, et le mode classique ne recompile pas ses shaders. **Mode natif** : une courte préparation est nécessaire, les shaders sont conservés. Ouvrir le launcher et cliquer sur « Mettre à jour » dans MODE DE JEU. Si la première préparation n'était pas terminée, elle reprend où elle s'était arrêtée.

## 1.5.0

- **Un deuxième mode de jeu, le mode natif (expérimental).** Le jeu devient un programme Windows, préparé une seule fois sur le PC à partir des fichiers du joueur. Sur le PC d'essai (RTX 3060 8 Go), il affiche environ 18 % d'images de plus à pied que le mode classique. Il demande une carte NVIDIA RTX de 8 Go ou plus, Resizable BAR et 10,5 Go libres. La préparation dure environ 45 minutes sur ce PC ; elle peut être arrêtée et reprise.
- **Le choix entre Classique et Natif se fait dans le launcher.** Le mode classique reste le choix par défaut. Si le natif ne démarre pas, le jeu se lance en classique. Sur une carte de 6 Go, une case « Essayer quand même » permet de tenter le natif, sans garantie.
- **Les mêmes profils et les mêmes sauvegardes dans les deux modes.** Le jeu ne peut plus être ouvert deux fois sur les mêmes sauvegardes.
- **Ses propres portraits pour les profils de sauvegarde**, dans un dossier `profils` à côté du launcher. Le jeu le crée au démarrage avec les 5 portraits d'origine : il suffit de remplacer une image en gardant son numéro.
- **Les réglages de FOV en première personne agissent de nouveau quand cette vue est choisie avec le bouton caméra.** Ils n'agissaient plus qu'avec l'option « Première personne forcée ».
- **Des copies de secours automatiques des sauvegardes.** Au démarrage du jeu et au changement de profil, la partie est copiée si elle a changé depuis la dernière copie. Les 10 dernières copies de chaque profil sont gardées, dans le dossier `save-backups`, à côté de `saves`. Rien n'est remis en place automatiquement : il faut recopier soi-même le contenu d'une copie dans le dossier du profil.
- **Une alerte quand la RAM du PC est presque saturée** et que d'autres applications en occupent beaucoup. Un message s'affiche quelques secondes en haut de l'image. Elle peut être désactivée dans le menu F10 (HUD et stats, « Alerte RAM »).
- **Le jeu se met en pause et coupe son son quand on passe sur une autre application** (Alt+Tab). Au retour, le son revient et le jeu attend dans son menu pause. Option activée par défaut, modifiable dans F10 (Affichage, « Pause en arrière-plan »).
- **Des à-coups moins longs en regardant derrière soi.** Les plus gros sont raccourcis, mais leur nombre reste le même.
- **Nouveaux réglages par défaut**, plus légers pour la carte, et caméra de véhicule activée (modifiables dans F10).
- **Le panneau d'accueil de MFG Unlocker ne bloque plus le clavier** au premier lancement.
- **La fenêtre du launcher ne devient plus toute étroite** après avoir été réduite dans la barre des tâches.

## 1.4.4

- **Moins de blocages quand le jeu affiche un effet pour la première fois.** Certains effets pouvaient figer l'image une à deux secondes, parfois plus. Le launcher fournit maintenant une liste d'effets connus, et le jeu les prépare à son démarrage. Une installation existante en profite tout de suite, une nouvelle à partir du deuxième démarrage. D'autres blocages restent possibles.
- **Un rapport prêt à envoyer après un plantage.** Une petite fenêtre propose de le préparer, sans nom Windows, nom du PC ni dossiers personnels. Rien n'est envoyé automatiquement, et la fenêtre peut être désactivée.
- **Un bouton « SIGNALER UN PROBLÈME » dans le launcher**, pour tout le reste.
- **Benchmark : les commandes sont bloquées pendant le test.** Manette, clavier et souris n'agissent plus sur le jeu, et un bandeau rappelle que ce n'est pas la partie du joueur. Alt+F4 permet d'arrêter. Les sauvegardes du joueur ne sont jamais utilisées ni modifiées.
- **Avertissement sur les cartes de 6 Go ou moins**, au-dessus du mode Performance : la mémoire peut se remplir dans les scènes chargées. Le launcher propose de passer en Performance, ou de garder son réglage.

Mise à jour : décompresser par-dessus l'installation existante, puis **ouvrir le launcher une fois**, même pour jouer ensuite par le raccourci. Le démarrage suivant est plus long, une seule fois : environ une minute de plus sur le PC d'essai (i5-12400F, SSD), davantage sur un PC plus lent. Pas de recompilation complète depuis la 1.4.3.

## 1.4.3

- **Moins de plantages sur les cartes Radeon récentes.** Certains effets de ray tracing pouvaient bloquer la carte et fermer le jeu en pleine partie (erreur `0x887A0006`). Le launcher reconnaît une carte AMD et met en place des shaders corrigés (d'après VODKA 0.8.0). Un joueur sur RX 9060 XT est passé d'un plantage après 18 minutes à plusieurs heures de jeu. D'autres plantages restent possibles.
- **NVIDIA et Intel gardent leurs shaders** : ce sont ceux de la 1.4.2.
- **Toutes les touches du clavier et de la souris dans les réglages du jeu.** Une nouvelle page « Clavier et souris » permet de changer chaque touche sans ouvrir `controls.ini` : à pied, en véhicule, en avion et en hélicoptère, dans les menus. Le changement est immédiat et enregistré. Une touche remplace un bouton de la manette : les actions que le jeu met sur le même bouton gardent la même touche.
- **Les 5 profils de sauvegarde s'affichent toujours sur l'écran d'accueil**, même après être passé sur un nouveau profil. Ils pouvaient disparaître au lancement suivant ; les sauvegardes n'étaient pas touchées.
- **Benchmark : plus de premier passage raté à cause des shaders.** Si les shaders ne sont pas prêts, le launcher propose de les compiler avant. Il charge ensuite la partie une première fois sans mesurer, environ 4 minutes, car le jeu ne demande ses derniers shaders qu'en partie. Cette préparation n'est refaite qu'après une compilation, une mise à jour des shaders ou un changement de pilote.
- **Conseiller en performances : n'importe quel réglage testé peut être choisi.** Le réglage conseillé est sélectionné au départ. Le réglage choisi s'applique tel quel, ou sert de point de départ avec « Personnaliser ».
- **Avertissement quand amertune est sur un disque dur**, dans « VÉRIFIER MON PC » et avant de compiler les shaders : la compilation et les chargements y sont bien plus longs. Mieux vaut déplacer le dossier sur un SSD.
- **La fenêtre du jeu porte le bon titre dès son ouverture.**

Mise à jour : décompresser par-dessus l'installation existante, les sauvegardes sont conservées. Dans un nouveau dossier, copier l'ancien dossier `data` pour les retrouver. **Carte AMD** : ouvrir le launcher une fois après la mise à jour, même pour jouer ensuite par le raccourci du bureau, et accepter de recompiler les shaders. **NVIDIA et Intel** : pas de recompilation des shaders depuis la 1.3.0.

## 1.4.2

- **Trouver le meilleur réglage pour son PC.** Le bouton BENCHMARK du launcher ouvre un conseiller en performances : il essaie jusqu'à 5 réglages et garde la plus belle image possible à 60 images par seconde fluides, frame generation comprise. Un clic applique le réglage conseillé. 20 minutes au plus.
- **Comparer Series S et Series X sur son PC.** Le test de performance rejoue la même minute de jeu dans les deux versions et donne les images réelles par seconde, le 1 % le plus lent, la fréquence et la température de la carte. Environ 7 minutes, résultat à copier pour le partager.
- **Les sauvegardes ne sont pas utilisées** : le benchmark a sa propre partie, et le jeu se lance et se ferme tout seul.
- **Un launcher redessiné** aux couleurs du logo, sur deux colonnes : tous les réglages tiennent dans une seule fenêtre moins haute, y compris sur les petits écrans.
- **La fluidité dans le titre de la fenêtre du jeu** : les images affichées par seconde, frame gen comprise, avec « Smooth » quand le rythme est régulier, sans ouvrir le compteur F12.
- **Mémoire vidéo mieux libérée** quand la carte est presque pleine, avec moins de déplacements de textures inutiles (d'après AMER 6.0.2).
- **Un cas de plantage évité** : le jeu continue quand un script cherche un élément dont le modèle est absent (d'après VODKA 0.9.1).

Mise à jour : décompresser par-dessus l'installation existante, les sauvegardes sont conservées. Dans un nouveau dossier, copier l'ancien dossier `data` pour les retrouver. Pas de recompilation des shaders depuis la 1.3.0.

## 1.4.1

- **Sa propre musique à la radio du jeu.** Une station « Ma musique » s'ajoute à la roue des radios, sans en remplacer aucune. Elle joue les morceaux du joueur dans un ordre aléatoire, avec leur titre et leur artiste sous la roue, et suit le volume radio du jeu. Aucun fichier du jeu n'est modifié.
  1. Ouvrir Amertune Launcher une fois : il crée le dossier `Ma musique` à côté de lui (`My music` si Windows n'est pas en français).
  2. Y déposer des morceaux (mp3, m4a, flac, wav, aac), directement ou dans des sous-dossiers.
  3. Lancer le jeu, monter en voiture et choisir la station. Tant que le dossier est vide, la roue reste celle d'origine.
- **Écran d'accueil plus calme** : les profils de sauvegarde apparaissent 4 secondes plus tard.

Mise à jour : décompresser par-dessus l'installation existante, les sauvegardes sont conservées. Dans un nouveau dossier, copier l'ancien dossier `data` pour les retrouver. Pas de recompilation des shaders depuis la 1.3.0.

## 1.4.0

- **5 profils de sauvegarde, à choisir dès l'écran d'accueil.** Chaque profil a sa propre partie et ses propres succès, avec son avatar, son nom et sa progression dans l'histoire. La partie existante est dans le premier profil. Y (Triangle), F ou Tab pour choisir, ou un simple clic ; double-clic pour lancer directement. X (Carré), F2 ou clic droit pour renommer. Le jeu s'ouvre ensuite sur le dernier profil utilisé.
- **Frame generation FSR : plus de traînée derrière le véhicule.** En voiture et en bateau, l'image reste nette autour du véhicule, dans les trois caméras.
- **Jumelles et lunettes de visée fluides.** La fréquence d'images reste stable pendant un zoom. Les objets lointains y sont un peu moins détaillés.
- **Cartes AMD : la compilation des shaders n'est plus redemandée à chaque lancement.**
- **Launcher : l'option qui coupait Microsoft Defender est retirée.** Si elle était cochée, recréer le raccourci depuis le launcher pour que Defender reste actif.

Mise à jour : décompresser par-dessus l'installation existante, les sauvegardes sont conservées. Dans un nouveau dossier, copier l'ancien dossier `data` pour les retrouver. Pas de recompilation des shaders depuis la 1.3.0.

## 1.3.0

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

## 1.2.0

- **Moins de saccades en roulant sur les cartes de 8 Go** : les textures en streaming peuvent occuper jusqu'à 6800 Mo de la carte au lieu de 6400. Sur une RTX 3060 8 Go dans les rues les plus chargées, les refus de chargement par minute sont passés d'environ 51 000 à 3 000 au pire, sans débordement vers la mémoire du PC. `LARP_STREAM_CAP_MB` permet de baisser la valeur (`0` remet 6400).
- **Plus de carrés noirs dans l'ombre du soleil** (GimzzyLarp #112, d'après Whiskey de frizzynero, par VODKA). **Recompile les shaders une fois** depuis le lanceur.
- **Mémoire de la carte réservée au jeu** sur les cartes de moins de 10 Go, et une marge gardée dans la mémoire du PC (GimzzyLarp #155, d'après Palmline).
- **Moins de plantages de script** : une lecture dans une référence vide d'un script donne 0 au lieu d'arrêter le jeu (AURA v17).
- **La distance de détail dynamique ne descend plus sous 0.5** : l'image reste plus nette quand les images par seconde baissent.
- **Lanceur** : nouveau bouton **VÉRIFIER MON PC**, qui contrôle la configuration et le tas de shaders NVIDIA de chaque exe et propose de le corriger. L'avertissement sur Defender précise que le raccourci sera aussi traité comme un virus.
- **Tous les réglages intégrés nativement au jeu** : l'écran Paramètres du jeu contient désormais l'ensemble des réglages d'amertune, à la manette comme à la souris : une intégration native qui supprime le besoin de passer par un second menu (le menu F10 reste disponible). Les changements s'appliquent tout de suite quand c'est possible. Affichage, Commandes et HUD complètent les onglets du jeu ; Mise à l'échelle, Première personne, Mémoire, Images et EXPERIMENTAL arrivent en nouveaux onglets. Repris de Native Settings de rdtg. `LARP_NATIVE_SETTINGS=0` le retire.

## 1.1.1

- **Visée précise en première personne rétablie** quand on passe en première personne par le cycle des caméras (bouton Affichage) : la visée Ironsight / Remember ne s'activait plus qu'avec l'option forcée.
- L'option « Vue à la première personne » s'appelle désormais **« Première personne forcée »**.
- **Lanceur** : demande de recompiler les shaders quand le pack de shaders a changé, et une compilation terminée n'est plus signalée à tort comme un échec.
- **Corrections d'image reprises de VODKA 0.9** : plus de points noirs qui clignotent sur la route mouillée sous les phares, plus de fenêtres d'immeubles lointaines blanches ou clignotantes la nuit, plus de moiré sur les vêtements, les grillages et les ponts (`LARP_SECONDARY_BIAS=1` le remet), ombres des lampes et des phares mieux dosées, couleur des reflets corrigée.
- **Pack de shaders mis à jour** (trois shaders) : le lanceur demande de recompiler les shaders une fois.

## 1.1.0

- **Support des cartes AMD** : le garde-fou du compilateur de shaders (repris de VODKA 0.8.0) empêche les plantages dans `amdxc64.dll`. Au premier lancement du nouveau lanceur, une carte AMD voit son ancien cache de shaders effacé une seule fois ; il suffit ensuite de recompiler les shaders. Rien ne change sur NVIDIA et Intel.
- **Compilation des shaders depuis le lanceur**, sans avoir le jeu sous les yeux : il tourne caché et se ferme tout seul. Le lanceur indique où en est le cache.
- **Le raccourci de lancement devient le bouton principal** du lanceur ; le bouton Jouer s'affiche si l'on coche « je passe par le lanceur à chaque fois ».
- **Onglet Première personne** dans le menu F10, rangé en Caméra, Gameplay et Image.
- **Caméra de conduite** en première personne (fp-drivecam de reqlay), **cycle des caméras** amélioré et activé par défaut, **appels nets** (le décor reste net pendant un appel) et **exposition en véhicule** (repris de Villain-FPS).
- **Frame gen plus stable** : quelques images sans données ne la coupent plus, ce qui supprime une source de saccades.
- Le menu F10 s'appelle désormais **AMERTUNE TUNING**.

## 1.0.6

- **Frame gen plus régulière sur RTX 20 et 30** (reprise de VODKA 0.8.0) : avec la génération d'images DLSS en x3 ou x4 via MFG Unlocker, le jeu ne fait plus l'attente Reflex avant chaque image, qui bloquait le processeur et rendait le rythme irrégulier. `LARP_SL_REFLEX_SLEEP=1` la remet.
- **Nouvelles notifications de succès** : une pastille rose et violette qui s'ouvre depuis un disque à trophée de la couleur du succès, puis se referme.
- **Un nouveau son de succès**, propre à amertune. Ton propre son : un fichier `achievement-sound.wav` (WAV PCM 16 bits, moins de 4 Mo) dans `data\7952987A\` le remplace.

## 1.0.4

- **Succès hors ligne** : enregistrés dans `achievements.json`, avec une notification en bas de l'écran.
- **Quitter le jeu** depuis le menu pause.
- **Densité automatique** de la foule et de la circulation (`LARP_DENSITY=auto`).
- **Longues parties** : les textures gardées en réserve sont libérées quand la mémoire vidéo dépasse sa limite, au lieu de rester bloquées au-dessus.


# English

## 1.5.2

- **More complete keyboard and mouse controls, in both modes**:
  - the mouse selects and confirms in every game menu: pause, game, settings, map;
  - keys 1 to 6 draw a weapon directly: bare hands, melee, handguns, tools, long guns, then others and throwables;
  - the map (M) and the view change (V) each have their own key;
  - on an AZERTY keyboard, the default keys are ZQSD. Keys already customised do not change;
  - a key already in use is swapped between the two actions instead of doing both;
  - in classic mode, when "keyboard and mouse" is chosen on the first start, the game shows where to change its keys.
- **Steadier frames on AMD cards, in classic mode.** Measured on an RX 7800 XT: the time difference between two frames drops from 3.5 to 0.9 ms, with almost the same frame rate. On by default, on AMD only.
- **Benchmark: native mode can be tested too.** The performance test and the advisor offer classic or native mode, and a new "Classic vs native" test compares the two.
- **The MFG Unlocker panel opens with Insert**, no longer with Backspace, which goes back in the menus. A key already chosen is kept.
- **F7 no longer changes the view.** First person is still available from the camera button and the F10 menu.
- **The "Game" page of the pause menu shows Amertune's version.**
- **Steadier native mode with MFG Unlocker.** On the test PC (RTX 3060, x3): about 7% more frames, and a much more even pace.
- **Slightly faster native mode with the shaders from Tequila 0.8.1.** About 3 to 4% more frames on the same PC, with no visible difference in the pictures compared.

**Updating: extract over the existing install, in the same folder.** Saves and settings are kept, and classic mode does not recompile its shaders from 1.5.1. For native mode, then open the launcher once and click "Update": a short preparation is needed. If the first preparation was not finished, it resumes where it stopped. Do not move or rename the folder: native mode would have to redo its whole preparation, sometimes more than half an hour.

## 1.5.1

- **Precise aim in first person now works right from a new game**, without restarting the game.
- **The button icons are the player's choice (classic mode): keyboard and mouse, Xbox or PlayStation.** A window asks once, at the first start. The choice can be changed in the F10 menu (Controls), without restarting the game. Until now the game chose by itself at start, from the controller that was plugged in.
- **The mouse works by itself in the minigames (classic mode)**: lock picking, car theft, safes, fishing. Until now Alt had to be held, which still works.
- **The "My music" radio keeps playing in the vehicle** when you get out and leave it running, and fades as you walk away.
- **The logs of the last 10 games are kept in each mode**, with their date, in the `logs` folder. Native mode only kept one. The oldest ones are deleted beyond 100 MB.

Updating: saves and settings are kept, and classic mode does not recompile its shaders. **Native mode**: a short preparation is needed; shaders are kept. Open the launcher and click "Update" in GAME MODE. If the first preparation was not finished, it resumes where it stopped.

## 1.5.0

- **A second way to play, native mode (experimental).** The game becomes a Windows program, prepared once on the PC from the player's own files. On the test PC (RTX 3060 8 GB), it shows about 18% more frames on foot than classic mode. It needs an NVIDIA RTX card with 8 GB or more, Resizable BAR and 10.5 GB of free space. Preparing takes about 45 minutes on that PC; it can be stopped and resumed.
- **Classic or Native is chosen in the launcher.** Classic mode stays the default. If native mode does not start, the game starts in classic mode. On a 6 GB card, a "Try anyway" box allows trying native mode, with no guarantee.
- **The same profiles and the same saves in both modes.** The game can no longer be opened twice on the same saves.
- **Custom portraits for the save profiles**, in a `profiles` folder next to the launcher. The game creates it at startup with the 5 original portraits: just replace a picture and keep its number.
- **The first-person FOV settings work again when that view is chosen with the camera button.** They only worked with the "Forced first person" option.
- **Automatic backup copies of the saves.** When the game starts and when the profile is changed, the save is copied if it has changed since the last copy. The last 10 copies of each profile are kept, in the `save-backups` folder, next to `saves`. Nothing is restored automatically: the content of a copy has to be copied back by hand into the profile's folder.
- **A warning when the PC's RAM is almost full** and other apps are using a lot of it. A message shows for a few seconds at the top of the picture. It can be turned off in the F10 menu (HUD & Stats, "Low RAM warning").
- **The game pauses and mutes its sound when switching to another app** (Alt+Tab). On return, the sound comes back and the game waits in its pause menu. On by default, can be changed in F10 (Display, "Pause in the background").
- **Shorter stutters when looking behind.** The biggest ones are cut down, but there are as many of them.
- **New default settings**, lighter on the graphics card, and vehicle camera on (can be changed in F10).
- **The MFG Unlocker welcome panel no longer blocks the keyboard** on the first start.
- **The launcher window no longer turns very narrow** after being minimised to the taskbar.

## 1.4.4

- **Fewer freezes when the game shows an effect for the first time.** Some effects could freeze the picture for one to two seconds, sometimes longer. The launcher now comes with a list of known effects, and the game prepares them as it starts. An existing install benefits right away, a new one from the second start. Other freezes remain possible.
- **A report ready to send after a crash.** A small window offers to prepare it, without the Windows name, the PC's name or personal folders. Nothing is sent automatically, and the window can be turned off.
- **A "REPORT A PROBLEM" button in the launcher**, for everything else.
- **Benchmark: controls are locked during the test.** Controller, keyboard and mouse no longer act on the game, and a banner says that this is not the player's own save. Alt+F4 stops it. The player's saves are never used or changed.
- **A warning on cards with 6 GB or less**, above Performance mode: the memory can fill up in busy scenes. The launcher offers to switch to Performance, or to keep the current setting.

Updating: extract over the existing install, then **open the launcher once**, even to play from the shortcut afterwards. The next start takes longer, once: about one more minute on the test PC (i5-12400F, SSD), more on a slower PC. No full recompile needed from 1.4.3.

## 1.4.3

- **Fewer crashes on recent Radeon cards.** Some ray tracing effects could hang the card and close the game mid-session (error `0x887A0006`). The launcher recognises an AMD card and puts fixed shaders in place (from VODKA 0.8.0). One player on an RX 9060 XT went from a crash after 18 minutes to several hours of play. Other crashes remain possible.
- **NVIDIA and Intel keep their shaders**: they are those of 1.4.2.
- **Every keyboard and mouse key in the game's own settings.** A new "Keyboard and mouse" page changes each key without opening `controls.ini`: on foot, in vehicles, in planes and helicopters, in menus. The change is immediate and saved. A key stands for a pad button: actions the game puts on the same button keep the same key.
- **The 5 save profiles always show up on the title screen**, even after switching to a new profile. They could be missing at the next start; saves were not affected.
- **Benchmark: no more failed first run because of shaders.** If the shaders are not ready, the launcher offers to compile them first. It then loads the save once without measuring, about 4 minutes, because the game only asks for its last shaders once in game. This preparation is only done again after a compile, a shader update or a driver change.
- **Performance advisor: any tested setting can be picked.** The recommended one is selected at first. The picked setting is applied as is, or used as a starting point with "Customize".
- **A warning when amertune is on a hard disk**, in "CHECK MY PC" and before compiling the shaders: compiling and loading take much longer there. Moving the folder to an SSD is better.
- **The game window has the right title as soon as it opens.**

Updating: extract over the existing install, saves are kept. In a new folder, copy the old `data` folder to get them back. **AMD card**: open the launcher once after updating, even to play from the desktop shortcut afterwards, and accept the shader recompile. **NVIDIA and Intel**: no shader recompile needed from 1.3.0.

## 1.4.2

- **Find the best settings for one's own PC.** The launcher's BENCHMARK button opens a performance advisor: it tries up to 5 settings and keeps the best picture that still gives a smooth 60 frames per second, frame generation included. One click applies the recommended settings. 20 minutes at most.
- **Compare Series S and Series X on one's own PC.** The performance test replays the same minute of play in both versions and gives the real frames per second, the 1% low, and the card's clock and temperature. About 7 minutes, with a result to copy and share.
- **Saves are not used**: the benchmark has its own, and the game starts and closes by itself.
- **A redrawn launcher** in the logo's colours, in two columns: every setting fits in one shorter window, small screens included.
- **Smoothness in the game window's title**: the shown frames per second, frame generation included, with "Smooth" when the pace is even, without opening the F12 counter.
- **Video memory released sooner** when the card is nearly full, with fewer needless texture moves (from AMER 6.0.2).
- **One crash case avoided**: the game goes on when a script searches for something whose model is missing (from VODKA 0.9.1).

Updating: extract over the existing install, saves are kept. In a new folder, copy the old `data` folder to get them back. No shader recompile needed from 1.3.0.

## 1.4.1

- **Your own music on the game's radio.** A "My music" station joins the radio wheel and replaces none. It plays the player's songs in random order, with their title and artist under the wheel, and follows the game's radio volume. No game file is modified.
  1. Open Amertune Launcher once: it makes the `My music` folder next to it (`Ma musique` when Windows is in French).
  2. Drop songs in it (mp3, m4a, flac, wav, aac), directly or in subfolders.
  3. Start the game, get in a car and pick the station. As long as the folder is empty, the wheel stays the original one.
- **A calmer title screen**: the save profiles show up 4 seconds later.

Updating: extract over the existing install, saves are kept. In a new folder, copy the old `data` folder to get them back. No shader recompile needed from 1.3.0.

## 1.4.0

- **5 save profiles, picked right on the title screen.** Each profile has its own game and its own achievements, with its picture, its name and its story progress. The existing game is in the first profile. Y (Triangle), F or Tab to choose, or just a click; double click to start right away. X (Square), F2 or right click to rename. The game then opens on the last profile used.
- **FSR frame generation: no more smear behind the vehicle.** In cars and boats, the picture stays sharp around the vehicle, in all three cameras.
- **Smooth binoculars and scopes.** The frame rate stays steady while zoomed. Distant objects are slightly less detailed there.
- **AMD cards: shader compilation is no longer asked for again at every launch.**
- **Launcher: the option that turned off Microsoft Defender is removed.** If it was ticked, recreate the shortcut from the launcher so Defender stays on.

Updating: extract over the existing install, saves are kept. In a new folder, copy the old `data` folder to get them back. No shader recompile needed from 1.3.0.

## 1.3.0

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

## 1.2.0

- **Fewer hitches while driving on 8 GB cards**: streamed textures may use up to 6800 MB of the card instead of 6400. On an RTX 3060 8 GB in the busiest streets, refused loads per minute went from about 51,000 to 3,000 at worst, with no spill into the PC's memory. `LARP_STREAM_CAP_MB` lowers it (`0` brings back 6400).
- **No more black squares in the sun's shadow** (GimzzyLarp #112, after frizzynero's Whiskey, by way of VODKA). **Compile the shaders once more** from the launcher.
- **Card memory reserved for the game** on cards under 10 GB, and room kept free in the PC's memory (GimzzyLarp #155, after Palmline).
- **Fewer script crashes**: a script reading through an empty reference gets 0 instead of ending the game (AURA v17).
- **Dynamic detail distance no longer drops under 0.5**: the picture stays sharper when the frame rate drops.
- **Launcher**: new **CHECK MY PC** button, which checks the requirements and each exe's NVIDIA shader heap and offers to fix it. The Defender warning now says the shortcut will be treated as a virus too.
- **Every setting built natively into the game**: the game's own Settings screen now holds all of amertune's settings, with a pad or a mouse: a native integration that removes the need for a second menu (the F10 menu is still there). Changes apply at once where they can. Display, Controls and HUD extend the game's tabs; Upscaling, First person, Memory, Frames and EXPERIMENTAL come as new tabs. From rdtg's Native Settings. `LARP_NATIVE_SETTINGS=0` leaves it out.

## 1.1.1

- **Precise first-person aim works again** when first person is reached through the camera cycle (View button): Ironsight / Remember aim only worked with the forced option.
- The "First-person view" option is now called **"Forced first person"**.
- **Launcher**: asks to compile the shaders again when the shader pack changed, and a finished compile is no longer reported as a failure.
- **Picture fixes from VODKA 0.9**: no more dark speckles flashing on wet roads under headlights, no more distant building windows stuck white or flashing at night, no more moiré on clothing, fences and bridges (`LARP_SECONDARY_BIAS=1` brings the old bias back), better-weighted local shadows from lamps and headlights, corrected reflection colour.
- **Shader pack updated** (three shaders): the launcher asks to compile the shaders once.

## 1.1.0

- **AMD card support**: the shader compiler guard (from VODKA 0.8.0) stops crashes in `amdxc64.dll`. On its first start, the new launcher clears an AMD card's old shader cache once; just compile the shaders again afterwards. Nothing changes on NVIDIA and Intel.
- **Compile shaders from the launcher** without watching the game: it runs hidden and closes by itself. The launcher shows how far along the cache is.
- **The launch shortcut is now the launcher's main button**; the Play button shows when "I'll go through the launcher every time" is ticked.
- **First person tab** in the F10 menu, split into Camera, Gameplay and Picture.
- **First-person driving camera** (reqlay's fp-drivecam), a better **camera cycle**, on by default, **phone focus** (the scene stays sharp during a call) and **vehicle exposure** (from Villain-FPS).
- **Steadier frame generation**: a few frames without data no longer switch it off, which removes a source of stutter.
- The F10 menu is now called **AMERTUNE TUNING**.

## 1.0.6

- **Steadier frame generation on RTX 20 and 30** (from VODKA 0.8.0): with DLSS frame generation at 3x or 4x through MFG Unlocker, the game no longer waits on Reflex before each frame, which held the processor and made the pace uneven. `LARP_SL_REFLEX_SLEEP=1` brings the wait back.
- **New achievement notices**: a pink and violet pill that opens out from a trophy disc in the achievement's colour, then closes back.
- **A new achievement sound**, amertune's own. Your own sound: an `achievement-sound.wav` file (16-bit PCM WAV, under 4 MB) in `data\7952987A\` replaces it.

## 1.0.4

- **Offline achievements**: saved in `achievements.json`, with a notice at the bottom of the screen.
- **Exit the game** from the pause menu.
- **Automatic crowd and traffic density** (`LARP_DENSITY=auto`).
- **Long sessions**: kept textures are released when video memory goes over its limit, instead of staying stuck above it.

