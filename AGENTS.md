# AGENTS.md : survival horror dans un hôpital

Cahier des charges, plan et règles de travail. **État : jeu recentré sur l'hôpital le 2026-12-19 (section 1). Contenu complet du début au générique, en attente de validation des sensations par l'utilisateur.**

Les valeurs chiffrées vivent dans `assets/data/*.ron`, qui font foi. Les noms (Inès, Valmer) et le titre (Ressac, au sens propre : le retour des vagues) sont conservés jusqu'à nouvel ordre.

## 1. Vision

Survival horror en 3D, à la troisième personne par-dessus l'épaule. **Inès**, femme aux cheveux aux épaules, ex-membre d'une unité d'intervention, est coincée de nuit dans l'hôpital de **Valmer**, ville côtière évacuée. Le joueur décide du rythme : explorer, écouter, compter ses balles.

**But :** trouver de quoi ouvrir l'escalier et quitter l'étage.

**Ton :** sérieux et cool, sans parodie ni répliques qui désamorcent la tension.

### Décisions validées par l'utilisateur

- **Hôpital seul, sans monstre géant** (2026-12-19) : après avoir rejoué, il n'a pas aimé la ruelle avec le monstre et trouve l'hôpital très bien. Ressac, les rues, le directeur, le vermillon et la synthwave ont été retirés. Le code reste dans l'historique git.
- **Taille :** l'étage actuel, peaufiné. Un jeu court mais fini, pas de second étage.
- Rust, desktop d'abord. Code compilable en WASM. La coop P2P n'est plus prévue (2026-12-23).
- Assets **mixtes** : packs libres pour les corps et leurs animations, scripts Blender pour les transformer et pour le reste.
- **Retirés à sa demande, ne pas réintroduire :** coffre, couteau, corps à corps, tiroirs et meubles à fouiller.

### Hors périmètre

Autres lieux, monstre géant, musique, réseau, doublage, artisanat complexe, niveaux de difficulté multiples, retour haptique avancé.

### Originalité

- L'image de référence (`Untitled-1.png`, signée par son artiste) sert **uniquement** à comprendre le style. Ne jamais la copier dans le dépôt, l'utiliser comme texture ni en reproduire la composition.
- Pas de nom, logo, silhouette reconnaissable, cri ou musique de Godzilla ou de Resident Evil. Inès ne doit pas ressembler à Jill Valentine.

## 2. Gameplay de survie

**Boucle :** explorer, trouver une ressource ou une clé, choisir entre combattre, contourner et fuir, revenir en salle sûre, ouvrir un raccourci, avancer.

**Contrôles :** `default.bindings.ron`, clavier, manette et écran tactile. Touches physiques : l'utilisateur a un clavier QWERTZ, lui parler de WASD.

**Ressources**
- Inventaire de 8 emplacements, extensible à 12. Une seule recette : 2 bandages = 1 trousse.
- Le HUD n'affiche les munitions qu'en visant ou en rechargeant. Santé en trois paliers, lisible sur la posture d'Inès, sans régénération.
- Armes : pistolet, fusil à pompe. Molette dans les deux sens, ou Q. Ranger l'une puis sortir l'autre prend du temps, sans tir possible.
- Tirer à vide lance le rechargement. Le clic ne s'entend que s'il ne reste aucune munition.
- Budget : de quoi tuer **environ 60 %** des ennemis, avec 60 % de balles de pistolet au but. Le reste se contourne ou se fuit.
- **Objets** : toujours posés en vue, aux mêmes endroits. On les repère d'un coup d'œil à leur aspect (section 4), sans marqueur ni fouille.
- **Portes** : fermée, elle arrête les corps. Ouverte, elle se range à plat contre le mur, du côté opposé à celui qui la pousse.

**Ennemis**

| Ennemi | Comportement | Réponse attendue |
|---|---|---|
| **Noyé** | Lent, encaisse, se relève parfois | Viser la tête pour économiser, les jambes pour ralentir, contourner |
| **Rampant** | Rapide, fragile, murs et plafonds, réagit au bruit | Écouter, tir court au fusil |

**Zones de dégâts :** elles suivent la posture affichée, de profil, en attaque et au sol. Dans la tête : 2 balles de pistolet pour un Noyé (5 dans le corps), 1 pour un Rampant, avec un son et une marque propres. Valeurs proposées, à confirmer par l'utilisateur.

Toute attaque est annoncée par un son et une pose lisibles. Aucune apparition d'ennemi dans le champ de vision ou à moins de 8 m, sauf séquence scriptée.

**Sauvegarde :** points de contrôle automatiques aux moments majeurs, choix de l'utilisateur « pour l'instant » : salle sûre et étapes clés, jamais pendant qu'un ennemi traque le joueur. Elle contient la graine.

## 3. Fin de partie

Tous les joueurs vivants dans l'escalier : écran de fin avec le générique. Le crédit de `pistol_dry.ogg` (CC BY 4.0) y est **obligatoire**, voir `assets/CREDITS.md`.

## 4. Direction artistique

Rendu de type **affiche sérigraphiée à l'encre** : aplats de 3 ou 4 couleurs, masses noires dominantes, hachures qui suivent le volume, trame de points discrète, contours irréguliers avec liseré d'ambiance, ciel uni et grand disque de lune à contre-jour. Palette et réglages dans `main.style.ron`.

- **Une seule palette** : bleu pétrole désaturé, encre, crème. Pas d'autre couleur, ni sang, ni interface.
- **Objets à ramasser** : aplat du ton `light`, sans hachures ni ombre, lisible même dans le noir, avec quelques pièces d'encre. Rien d'autre dans le décor ne doit avoir cet aspect, hormis lampes et voyants.
- Objets et ennemis restent lisibles. La couleur n'est jamais le seul signal.

**Rendu :** `InkMaterial` écrit un *ton* (0 encre, 1 ombre, 2 ambiance, 3 lumière), la profondeur et la normale dans une cible flottante. `InkPost` trace les contours et traduit les tons en couleurs.

- Tout objet 3D vu par la caméra du monde doit utiliser `InkMaterial`. Un `StandardMaterial`, un gizmo ou une particule transparente donne des couleurs absurdes : utiliser une seconde caméra ou des formes opaques encrées.
- Les intensités des lumières sont des valeurs graphiques (autour de 1), pas des lux ni des lumens.
- Hachures ancrées à la surface (UV pour les personnages, triplanaire en espace objet pour les décors), jamais en espace écran.
- Shaders en WESL, le format de Bevy 0.20.

## 5. Assets

| Élément | Source |
|---|---|
| Inès, Noyé, Rampant et leurs animations | Base et packs Quaternius (CC0), par `tools/blender/ines.py` et `creatures.py`. Fonctions communes dans `rig.py` |
| Armes | `tools/blender/guns.py` |
| Décor, objets à ramasser | Formes posées par le code, `game_client/src/level` |
| Textures d'encre | Générées par le code |
| Sons | `tools/audio/` : `sfx.py`, `survival.py` (synthèse), `gunshot.py` (CC0), `handling.py` (CC0 et CC-BY) |

- **Os souples** : `loose_<nom>_<rang>` dans un modèle. Le jeu les fait pendre (`creatures/strands.rs`) : cheveux et algues des Noyés.
- **Cheveux d'Inès** : la coupe aux épaules d'origine, fixée à la tête. Queue de cheval et mèches souples essayées puis refusées par l'utilisateur, ne pas y revenir.
- **Ennemis** : le Noyé a deux tenues dans le même fichier (`patient`, `orderly`), choisies par `NetId`. `creatures.py` écrit aussi `data/<ennemi>.anatomy.ron`, d'où la simulation tire les zones de dégâts : **toujours régénérer les deux ensemble**.

- Format `.glb`, 1 unité = 1 m, Y vers le haut. Scripts Blender et leur sortie sont versionnés, relançables avec `blender -b`.
- **Vérifier la licence avant chaque import** et inscrire source, auteur, licence et modifications dans `assets/CREDITS.md`. Préférer CC0, accepter CC-BY. Refuser NC, ND et licence absente. Le dépôt est public : aucun asset dont la licence interdit de redistribuer les fichiers bruts.

## 6. Audio

- Nappes graves, vent, mer, métal, longs silences. Pas de musique.
- Les sons d'ennemis sont spatialisés et prioritaires dans le mixage.
- **Tirs** : aucun écho artificiel dans les fichiers.
- `survival.py` : le rang d'un son fixe sa graine. Un son retiré laisse une entrée `None`, un nouveau va à la fin.
- **Volumes** : `audio/volume.rs` pose un gain sur le canal `Effects`. Ne pas utiliser `set_volume` de `bevy_kira_audio`, qui écrase le volume propre à chaque son, ni le canal `Audio`, qui échappe aux réglages.

## 7. Architecture technique

**Pile** (versions dans `Cargo.toml`) : Bevy 0.20, `avian3d`, `bevy-tnua`, `leafwing-input-manager`, `vleue_navigator`, `bevy_kira_audio`, `bevy_asset_loader`.

- Versionner `Cargo.lock`. Ne pas changer de version de Bevy au milieu d'un jalon.
- L'API de Bevy change à chaque version : consulter la documentation de la **version installée** plutôt que sa mémoire.
- Nouvelle dépendance : compatible WASM, maintenue, et vraiment utile ?
- `bevy-tnua-avian3d` fait compiler `bevy_render` avec `game_core` : ne pas s'en servir dans `game_core`.

**Organisation**
- `crates/game_core` : simulation, sans rendu, audio ni fenêtre. Ne dépend **jamais** de `game_client`.
- `crates/game_client` : présentation (rendu, caméra, animation, audio, UI, entrées).
- `crates/game_app` : binaire, assemble les plugins.
- `assets/{data,levels,models,textures,audio,shaders}`, `tools/{blender,audio}`, `web/`.

Chaque domaine est un plugin Bevy. Pas de crate réseau vide.

```
périphériques → PlayerIntent → game_core (FixedUpdate, 60 Hz) → état + événements → game_client
```

Rendu et audio **lisent** la simulation et ne la modifient jamais. `loading.rs` publie les réglages comme ressources.

### Joueur

- **Faire apparaître un joueur** : poser `PlayerId` et un `Transform`. `game_core` ajoute corps, arme et contrôleur ; `game_client` ajoute le modèle.
- **Déplacement** : `steer` fait pivoter la vitesse avant de l'ajuster, sinon tourner en courant freine Inès. L'esquive y est aussi, pas dans l'action `Dash` de Tnua.
- **Demandes ponctuelles** (`fire`, `reload`, `dodge`) : elles restent vraies dans `PlayerIntent` jusqu'au prochain pas de simulation, qui les consomme.
- **Visée** : les tirs partent de l'œil d'Inès (`BodyTuning::eye`) vers le point montré par le centre de l'écran. Le client calcule la direction, la simulation ajoute la dispersion.
- **Animation** : squelette coupé à la taille par deux masques. Les pas de côté sont obtenus par torsion, seulement en visant. Les poses « haut » et « bas » du fusil sont à 60 degrés (`SHOTGUN_PITCH`, dans `ines.py` et dans le client), celles du pistolet à 90.
- **Armes** : os `weapon` en main, `stow_pistol` et `stow_shotgun` pour l'arme rangée, visible sur elle. La même animation sert à ranger et, à l'envers, à sortir. La course de la pompe est la même courbe dans `ines.py` et `pump_offset`.
- **Changement d'arme** : `Weapon::switching`, seul chemin, y compris depuis l'inventaire. `Weapon::kind` change à mi-course.
- **Caméra près des murs** : les sphères de collision rétrécissent à chaque étape (cou, épaule, recul), sinon la caméra tremble.
- **Visée stable** : en visant, la caméra ne dépend que du regard, sans lissage dans le temps. Corps et lampe suivent alors `ShoulderCamera::focus_point` à chaque image, pas `Facing`, qui avance à 60 Hz et tremble à 144 Hz.

### Survie et niveau

- **Munitions** : la réserve est ce que contient l'inventaire.
- **Inventaire** : il ne change que par des messages `InventoryRequest`, traités dans `Update` pour fonctionner pendant la pause.
- **Navigation** : deux maillages, refaits quand une porte change. Le Noyé pousse les portes, le Rampant non. Les salles sûres en sont exclues.
- **Sauvegarde** : zones `checkpoints` du niveau, actives au premier passage si aucun ennemi ne traque le joueur. Une seule sauvegarde, stockée derrière `SaveSlot` (fichier `ressac/partie.ron` sur desktop, mémoire sur le web pour l'instant).
- **Niveau** : `assets/levels/hospital.level.ron`. `game_core` pose la simulation, `game_client/src/level` l'habille.
- **Portes** : `Door::open` est la décision, `Ajar` l'ouverture réelle du battant. À part, car tout changement de `Door` refait la navigation. Un test refuse tout meuble ou mur sur le trajet d'un battant : sinon, changer son `hinge`.
- **Postures et zones** : `enemies/anatomy.rs` choisit l'animation et son instant (`Posture`), le client les rejoue tels quels. Les balles et le viseur passent par `Targets::trace`, qui ignore le volume grossier arrêtant les corps.
- **Formes fixes entre elles** (décor, porte, objet, articulation d'un ennemi) : toujours passer par `InkBatch`, qui les fond par secteur ou par objet. Clarté et lueur vont dans la couleur des sommets. Une pièce dont le matériau change reste à part. Chaque vue d'ombre redessine chaque entité, même hors du cône de vision : la lune voit tout l'étage, une lampe compte six vues, et seules les deux plus proches calculent la leur.
- **Surfaces cachées** : `DepthPrepass` évite d'éclairer et de hachurer ce qu'un mur masque.
- **Synchronisation verticale** : `Fifo` avec 3 images d'avance (`Settings::frame_latency`). Avec 2, la cadence tombait par périodes de 144 à 90-110 images/s sans que la carte graphique soit chargée.
- **Performance** : `main.rs` retire `INDIRECT_FIRST_INSTANCE` (tri des objets sur le processeur, plus rapide ici, à réévaluer au-delà de quelques milliers d'objets) et limite à 6 fils (`MAX_THREADS`). Ne pas revenir dessus sans mesurer.

### Menus, options et web

- `ui::Overlay` dit quel menu recouvre le jeu. Pour charger depuis un menu, appeler `Curtain::close` (fondu au noir), pas `NextState`.
- Options dans `settings.rs` : `ressac/options.ron` sur desktop, `localStorage` sur le web. `--size`, `--screenshot`, `--bench` et `--act` les ignorent.
- Police Noto Sans réduite au latin : celle de Bevy n'a pas tous les accents.
- `Render Resolution` réduit la 3D seule (`render/scale.rs`), l'interface reste nette.
- **Échap sur le web** rend la souris au navigateur sans prévenir le jeu : `follow_browser` ouvre la pause. Audio et capture de la souris exigent une action de l'utilisateur, le menu titre en tient lieu.
- **Souris lente sous Firefox Wayland** : limite du navigateur, qui tronque les mouvements au pixel. Le jeu ne peut pas la corriger.
- **Lampes sur le web** : WebGL2 limite les couples lampe et tuile d'écran, au-delà une partie de l'image reste noire. `bound_clusters` (`render/post.rs`) fixe une petite grille, sûre jusqu'à 32 lampes par niveau.

### Écran tactile

- `input/touch.rs` traduit les doigts en `Action`, `ui/touch.rs` les dessine. Places et sensibilités dans `default.bindings.ron` ; un test refuse les boutons qui se chevauchent ou sortent de l'écran.
- `TouchMode` suit le dernier appareil utilisé : un contact affiche les commandes, une touche, un clic ou la manette les retire. Tout texte qui cite une touche doit avoir sa version tactile.
- Viser est une bascule, car les deux pouces sont pris. Le doigt qui tire continue de viser. Les boutons sans utilité sur le moment sont cachés. `Fire` et `Interact` partagent la meilleure place, arme levée ou baissée.
- **Taille des commandes** : `TouchLayout::unit`, séparée de `UiScale`. Un pouce ne rétrécit pas avec l'écran, et l'utilisateur a trouvé les boutons trop petits quand ils suivaient les menus.
- **Regard au doigt** : sensibilité propre, arme levée comprise, et accélération sur les gestes vifs (`flick_gain`). Sans elle, viser ne tournait pas assez.
- **Plein écran sur téléphone** : fait par `web/index.html`, pas par winit, car le navigateur exige un geste et seul le lever du doigt en est un. Chaque contact y revient et verrouille le paysage. L'option `phone_fullscreen` passe par l'attribut `data-fullscreen`. Là où le navigateur le refuse (iPhone), seul l'ajout à l'écran d'accueil (`manifest.webmanifest`) retire les barres.
- **Taille de l'interface** : `fit_interface` règle `UiScale` pour que 760 × 560 unités tiennent toujours. Tout nouvel écran doit y entrer, et un calcul en pixels d'écran doit être divisé par `UiScale`.
- **Ne jamais capturer la souris au doigt** : `requestPointerLock` n'existe pas sur tous les navigateurs mobiles.
- Au premier lancement sur un téléphone, la 3D est rendue à 60 %.

### Règles de la simulation

Écrites pour la coop, abandonnée depuis. Le code et les tests les suivent, et elles gardent la simulation séparée des périphériques.

1. La simulation lit `PlayerIntent` (direction de visée comprise), jamais le clavier, la souris ou la caméra.
2. Aucun code de `game_core` ne suppose un joueur unique : pas de `Single<&Player>`, toujours itérer ou cibler par `PlayerId`. Les ennemis raisonnent sur un **ensemble** de joueurs.
3. Inventaire, santé et intentions sont des composants **par joueur**.
4. Ennemis, objets et portes portent un identifiant stable (`NetId`), pas seulement une `Entity`.
5. Les changements d'état importants passent par des événements explicites et sérialisables.
6. Tout hasard de simulation vient de la ressource `GameRng`, à graine.
7. La pause est une demande que la simulation peut refuser.

### Règles pour le WASM

1. `cargo wasm` passe **à chaque jalon**.
2. Pas de `std::fs`, `std::thread`, `std::net` ni `std::time::Instant` hors de `platform/`. Utiliser l'`AssetServer`, les tâches Bevy et `Time`.
3. Cible : **WebGL2**, décidé avec l'utilisateur (WebGPU désactivé par défaut dans Firefox sous Linux). Pas de compute shader ni de storage buffer, une seule lumière directionnelle à une cascade, une seule lampe ponctuelle à ombres, pas d'ombre pour la lampe torche quand la lune en projette (`render::WEBGL2`). Tout effet qui en demande plus doit pouvoir être désactivé.

### Performance

60 images/s en 1080p sur un GPU de milieu de gamme, soit 16,6 ms. Au plus 12 ennemis actifs. La machine de développement (RTX 4060 Ti, 28 threads) est plus puissante que la cible : garder de la marge. L'hôpital y tourne entre 3 et 3,5 ms par image en 1080p. Reste à mesurer sur un GPU de milieu de gamme.

## 8. Jalons

Un jalon est terminé quand ses critères sont **vérifiés en lançant le jeu**, pas seulement quand le code compile.

### [x] M0 : Fondations
### [x] M1 : Preuve de style

### [ ] M2 : L'hôpital, du début à la fin
Contenu réalisé. **Reste à valider par l'utilisateur, en main :**
- [ ] une partie complète : tension, rareté des munitions, durée ;
- [ ] les modèles du Noyé et du Rampant, leurs annonces d'attaque ;
- [ ] les zones de dégâts : tête x2,5 pour le Noyé, une balle pour le Rampant ;
- [ ] le fusil à l'épaule et la durée du changement d'arme ;
- [ ] les portes et les objets en aplat clair ;
- [ ] la marche, la manette, les sons à l'oreille, dont le nouveau tir à la tête.

### [ ] M3 : Finition
Équilibrage, mixage, paquets Linux et Windows. Mesure sur un GPU de milieu de gamme. Options restantes : réassignation de toutes les touches, aide à la visée, taille du texte, maintien ou bascule, et accessibilité (section 10).
**Critères :** aucun blocage connu, performance tenue.

### Plus tard
- **Web :** `.github/workflows/pages.yml` publie déjà sur GitHub Pages à chaque commit sur `main`. Restent : sauvegarde dans le navigateur, chargement progressif, mesures en WebGL2.
- **Contrôles mobiles** : réalisés. Premier essai de l'utilisateur sur son téléphone le 2026-12-23 : déplacement validé ; plein écran, regard et taille des boutons repris, à revalider en main. Si besoin, l'aide à la visée.

## 9. Vérification

```
cargo dev                        lance le jeu, Bevy lié dynamiquement
cargo dev -- --scene creatures   ouvre une scène (hospital, test, creatures)
cargo fmt --all --check
cargo lint                       clippy, avertissements refusés
cargo test --workspace
cargo wasm                       vérifie game_core et game_client en WASM
```

- `game_core` se teste **sans fenêtre** (`MinimalPlugins`). Certaines simulations tournent avec **deux joueurs** pilotés par des intentions artificielles.
- Pour un changement visuel, produire une capture et la **regarder**. Vérifier aussi en 21:9 : l'écran de l'utilisateur est un 3440×1440 à 144 Hz.

**Options de lancement**

| Option | Effet |
|---|---|
| `--seed <n>`, `--threads <n>`, `--size <l,h>` | Graine, fils, taille de fenêtre |
| `--screenshot <fichier>`, `--frames <n,écart>` | Capture, captures successives |
| `--bench <images>` | Mesures, dont le temps GPU par passe |
| `--settings player` | Mesure avec les options du joueur : plein écran, synchronisation verticale |
| `--act <actions>` | Pilote automatique par les vraies entrées : `aim`, `fire`, `turn`, `nod` (caméra haut et bas), `swap` (change d'arme une fois), `swaps` (sans cesse), `confirm` (valide les menus), `touch` (montre les commandes tactiles)... |
| `--look <droite,haut>`, `--spawn <x,z>` | Regard et position de départ |
| `--camera-offset <x,y,z>` | Vue extérieure fixée sur Inès, salle de test |

**Exemples**
- Sensation sans clavier : `cargo dev -- --scene test --act aim,fire --frames 6,1 --screenshot <fichier>`
- Situation précise : `cargo dev -- --scene hospital --spawn 24,17 --look 20,0`
- Tous les ennemis dans leurs poses : `cargo dev -- --scene creatures`

**À savoir**
- `--bench` : lancer seul et répéter. Une moyenne de 16,67 ms signifie que le compositeur a bridé la cadence. Il coupe la synchronisation verticale : pour une cadence ressentie trop basse, ajouter `--settings player` et regarder les images en retard.
- Essayer des réglages sans toucher au dépôt : pointer `BEVY_ASSET_ROOT` vers un dossier contenant une copie de `assets/`.
- Avec `--scene`, la sauvegarde reste en mémoire. Sinon, changer `XDG_DATA_HOME` l'isole pendant un essai.
- Reproduire les limites du web en natif : `WGPU_SETTINGS_PRIO=webgl2`.
- Raccourci de dev : F12 capture dans `screenshots/`.
- Raccourcis encore souhaités : téléportation, invincibilité, munitions, affichage de la navigation et des collisions.

## 10. Accessibilité et confort

Sous-titres et indications sonores, taille du texte, champ de vision, aide à la visée, maintien ou bascule pour viser et sprinter, palettes pour daltoniens. Aucun flash rapide répété.

## 11. Règles de travail

- Lire ce fichier en entier avant de coder. Avancer **un jalon à la fois** et garder le jeu lançable.
- Code et identifiants en anglais. Textes du jeu **en anglais**, dans `en.locale.ron` : vocabulaire habituel du genre, concis, sans style littéraire (`Open`, `Handgun Ammo`, `Locked`). Une porte verrouillée affiche aussi `Open`, on découvre le verrou en essayant.
- Aucune valeur d'équilibrage en dur : `assets/data/`.
- Pas de `unwrap()` sur des données externes ou des assets. Pas de `unsafe` sans justification écrite.
- Mettre ce fichier à jour quand une décision change, avec la raison. Y garder ce qui sert pour la suite : ni journal de ce qui est vérifié, ni valeurs déjà dans les données.
- Demander à l'utilisateur avant de modifier une décision validée (section 1), d'ajouter un asset payant ou de publier quoi que ce soit.
