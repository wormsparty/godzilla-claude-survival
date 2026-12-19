# AGENTS.md : jeu de survie / action avec monstre géant

Cahier des charges, plan et règles de travail. **État : M0 et M1 terminés. M2 à M5 réalisés, en attente de validation des sensations par l'utilisateur. Ne pas commencer M6 sans lui avoir demandé.**

Les valeurs chiffrées vivent dans `assets/data/*.ron`, qui font foi. Les noms (Inès, Valmer, Ressac) sont conservés jusqu'à nouvel ordre.

## 1. Vision

Survival horror en 3D, à la troisième personne par-dessus l'épaule. **Inès**, femme aux cheveux longs, ex-membre d'une unité d'intervention, est coincée de nuit dans **Valmer**, ville côtière évacuée.

| | Survie (par défaut) | Monstre présent |
|---|---|---|
| Rythme | Le joueur décide : explorer, écouter, compter ses balles | Le monstre décide : courir, s'abriter, saisir une ouverture |
| Espace | Intérieurs étroits, recoins, portes | Le décor s'ouvre, se casse, l'échelle explose |
| Couleur | Bleu pétrole désaturé, encre, crème | Vermillon incandescent |
| Son | Ambiance, silence, bruits lointains | Synthwave rythmée |

**But :** tuer le monstre, **Ressac**. Chaque apparition permet de l'affaiblir un peu, et ces dégâts sont conservés jusqu'au face-à-face final.

**Ton :** sérieux et cool, sans parodie ni répliques qui désamorcent la tension. Ressac impressionne par sa masse, sa lenteur apparente et les conséquences de ses gestes.

### Décisions validées par l'utilisateur

- Rust, desktop d'abord. Code compilable en WASM et prêt pour la coop P2P, sans implémenter la coop maintenant.
- Assets **mixtes** : packs libres pour les humanoïdes et leurs animations, scripts Blender pour le monstre et les décors.
- Apparitions **hybrides** : certaines scriptées, d'autres décidées par un directeur.
- Première version : **30 à 45 minutes**, 3 ou 4 apparitions, puis le combat final.
- **Retirés à sa demande, ne pas réintroduire :** coffre, couteau et corps à corps.

### Hors périmètre

Portage web soigné, réseau, doublage, monde ouvert, artisanat complexe, niveaux de difficulté multiples, retour haptique avancé. Rien au-delà des quatre zones avant la fin de M8.

### Originalité

- L'image de référence (`Untitled-1.png`, signée par son artiste) sert **uniquement** à comprendre le style. Ne jamais la copier dans le dépôt, l'utiliser comme texture ni en reproduire la composition.
- Pas de nom, logo, silhouette reconnaissable, cri ou musique de Godzilla ou de Resident Evil. Inès ne doit pas ressembler à Jill Valentine, et Ressac garde sa propre anatomie (section 5).

## 2. Gameplay de survie

**Boucle :** explorer, trouver une ressource ou une clé, choisir entre combattre, contourner et fuir, revenir en salle sûre, ouvrir un raccourci, avancer.

**Contrôles :** `default.bindings.ron`, clavier et manette. Touches physiques : l'utilisateur a un clavier QWERTZ, lui parler de WASD.

**Ressources**
- Inventaire de 8 emplacements, extensible à 12. Une seule recette : 2 bandages = 1 trousse.
- Le HUD n'affiche les munitions qu'en visant ou en rechargeant. Santé en trois paliers, lisible sur la posture d'Inès, sans régénération.
- Armes : pistolet, fusil à pompe, pistolet de détresse (à faire : rare, étourdit et sert contre Ressac).
- Tirer à vide lance le rechargement. Le clic ne s'entend que s'il ne reste aucune munition.
- Budget : de quoi tuer **environ 60 %** des ennemis, avec 60 % de balles de pistolet au but. Le reste se contourne ou se fuit.
- Les conteneurs aléatoires peuvent favoriser ce qui manque, dans des bornes fixes. Les objets visibles posés dans le niveau ne changent jamais.

**Ennemis**

| Ennemi | Comportement | Réponse attendue |
|---|---|---|
| **Noyé** | Lent, encaisse, se relève parfois | Viser les jambes, économiser, contourner |
| **Rampant** | Rapide, fragile, murs et plafonds, réagit au bruit | Écouter, tir court au fusil |
| **Cuirassé** (M6) | Rare, blindé de face, charge | Éviter, ou exposer son dos |

Toute attaque est annoncée par un son et une pose lisibles. Aucune apparition d'ennemi dans le champ de vision ou à moins de 8 m, sauf séquence scriptée.

**Sauvegarde :** points de contrôle automatiques aux moments majeurs, choix de l'utilisateur « pour l'instant » : salle sûre, étape clé, avant chaque apparition scriptée, après le départ du monstre, avant le combat final. Jamais pendant une apparition. Elle contient la graine et l'état du directeur.

## 3. Le monstre

**Cycle :** `Dormant → Omen → Arrival → Rampage → Retreat → Dormant`. Pendant le présage, la couleur n'a pas changé. À l'arrivée, le contrôle est conservé dès que possible. Le départ a une raison visible, et le calme doit sembler suspect.

| Moment | Type | Idée |
|---|---|---|
| Sortie de l'hôpital | Scripté | Une façade est arrachée, première révélation de son échelle |
| Rues ou retour en arrière | Directeur, 1 garantie avant le métro | Poursuite de rue en rue, ou œil derrière les fenêtres |
| Station de métro | Scripté | Le plafond cède, fuite dans le tunnel inondé |
| Rues hautes ou accès au port | Directeur, 1 possible | Passage au loin qui peut dégénérer |
| Port | Scripté | Face-à-face final |

**Directeur :** probabilité croissante modulée par tension, santé, ressources et zone. Au moins 4 min entre deux apparitions, jamais en salle sûre, pendant une énigme ou une cinématique, ni sans chemin de fuite. Au plus 2 faux présages par partie. Il choisit parmi les scénarios déclarés par la zone et **n'improvise jamais** un emplacement.

**L'affaiblir** est une **opportunité risquée, jamais une obligation** :
- **Environnement**, source principale : camion-citerne, grue, ligne à haute tension, harpon du port.
- **Points faibles** : branchies lumineuses, ouvertes après certaines attaques. Ailleurs, les balles ricochent avec un retour clair.
- Une blessure importante laisse une **marque visible et permanente** et modifie légèrement le combat final.
- 10 000 PV, plafond de 500 par apparition et de 2 000 avant la fin : il arrive au final avec au moins 80 % de sa vie. Une partie sans aucun dégât doit rester gagnable.

**Combat final au port (8 à 10 min)**
1. **Survivre** : quais balayés, conteneurs projetés, apprentissage des attaques.
2. **Piéger** : activer grue, harpon et alimentation électrique pendant qu'il détruit l'arène.
3. **Achever** : il est à terre, Inès termine à pied. Retour au silence et à l'aube.

Un minimum de munitions renouvelables dans l'arène évite tout blocage.

**Contraintes techniques**
- Environ 55 m de haut. Pieds et mains sont des corps cinématiques. Attaques par volumes explicites, synchronisés avec l'animation et annoncés par une ombre, un son ou une zone.
- Destruction **pré-découpée**, pas de fracture en temps réel.
- La caméra cadre Ressac sans masquer Inès ni provoquer de nausée.

## 4. Direction artistique

Rendu de type **affiche sérigraphiée à l'encre** : aplats de 3 ou 4 couleurs, masses noires dominantes, hachures qui suivent le volume, trame de points discrète, contours irréguliers avec liseré d'ambiance, ciel uni et grand disque de lune à contre-jour. Palettes et réglages dans `main.style.ron`.

- **Le vermillon est réservé au monstre**, nulle part ailleurs : ni sang, ni interface, ni objets.
- **Objets à ramasser** : ton `light` de la palette en cours, sans couleur dédiée, choisi par l'utilisateur après essais.
- Objets et ennemis restent lisibles dans les deux palettes. La couleur n'est jamais le seul signal.

**Rendu :** `InkMaterial` écrit un *ton* (0 encre, 1 ombre, 2 ambiance, 3 lumière), la profondeur et la normale dans une cible flottante. `InkPost` trace les contours et traduit les tons en couleurs. `PaletteBlend` (0 à 1) règle la bascule.

- Tout objet 3D vu par la caméra du monde doit utiliser `InkMaterial`. Un `StandardMaterial`, un gizmo ou une particule transparente donne des couleurs absurdes : utiliser une seconde caméra ou des formes opaques encrées.
- Les intensités des lumières sont des valeurs graphiques (autour de 1), pas des lux ni des lumens.
- Hachures ancrées à la surface (UV pour les personnages, triplanaire en espace objet pour les décors), jamais en espace écran.
- Shaders en WESL, le format de Bevy 0.20.

## 5. Assets

| Élément | Source |
|---|---|
| Inès et ses animations | Base et packs Quaternius (CC0), par `tools/blender/ines.py` |
| Ennemis (M6) | Bases libres modifiées, squelette partagé avec Inès autant que possible |
| Ressac, décors (M6) | Scripts Blender. Décors en kit modulaire sur une grille de 2 m |
| Textures d'encre | Générées par script |
| Sons | `tools/audio/` : `sfx.py`, `survival.py`, `monster.py` (synthèse), `gunshot.py` (CC0), `handling.py` (CC0 et CC-BY) |
| Musique | `tools/audio/music.py`, provisoire : l'utilisateur l'adaptera ou la remplacera |

**Cheveux d'Inès (M6) :** longs, attachés bas ou lâchés, en mèches géométriques avec 6 à 10 os secondaires à physique simple.

**Anatomie de Ressac :** créature marine bipède et voûtée, bras très longs, crête dorsale en lames de corail, branchies lumineuses sur le cou et les flancs, queue en éventail, tête étroite sans ressemblance avec un T. rex. Si le modèle par script est trop rudimentaire, miser sur la silhouette et l'ombre, ou demander un modèle à l'utilisateur.

- Format `.glb`, 1 unité = 1 m, Y vers le haut. Scripts Blender et leur sortie sont versionnés, relançables avec `blender -b`.
- **Vérifier la licence avant chaque import** et inscrire source, auteur, licence et modifications dans `assets/CREDITS.md`. Préférer CC0, accepter CC-BY. Refuser NC, ND et licence absente. Le dépôt est public : aucun asset dont la licence interdit de redistribuer les fichiers bruts.
- Tout système fonctionne d'abord avec des **formes provisoires**.
- Objectif de poids : 150 Mo au total.

## 6. Audio

- **Survie** : nappes graves, vent, mer, métal, longs silences, pas de mélodie continue.
- **Monstre** : synthwave, en cinq pistes synchronisées mixées selon l'intensité par `audio/music.rs` et `main.music.ron`. Le combat final développe le même thème, puis silence à la mort de Ressac.
- Les sons d'ennemis sont spatialisés et prioritaires dans le mixage.
- Toutes les pistes jouent en permanence, même muettes. Kira peut les lancer dans deux blocs différents : `align` rattrape l'écart.
- **Remplacer la musique** : garder les noms de fichiers et une longueur identique pour toutes les pistes, puis reporter tempo et nombre de mesures dans `main.music.ron` et dans le test `bars_follow_the_generated_files`.
- **Tirs** : aucun écho artificiel dans les fichiers. Deux séries, intérieur et plein air, choisies par la ressource `Acoustics` : chaque niveau doit la fixer.
- **Volumes** : `audio/volume.rs` pose un gain sur les canaux `Music` et `Effects`. Ne pas utiliser `set_volume` de `bevy_kira_audio`, qui écrase le volume propre à chaque son, ni le canal `Audio`, qui échappe aux réglages.

## 7. Architecture technique

**Pile** (versions dans `Cargo.toml`) : Bevy 0.20, `avian3d`, `bevy-tnua`, `leafwing-input-manager`, `vleue_navigator`, `bevy_kira_audio`, `bevy_asset_loader`. Pour la coop, plus tard : `bevy_replicon` et WebRTC, par exemple `matchbox` (vérifier sa compatibilité avec Bevy 0.20).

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

Rendu et audio **lisent** `MonsterPhase` et ne la modifient jamais. `loading.rs` publie les réglages comme ressources.

### Joueur

- **Faire apparaître un joueur** : poser `PlayerId` et un `Transform`. `game_core` ajoute corps, arme et contrôleur ; `game_client` ajoute le modèle.
- **Déplacement** : `steer` fait pivoter la vitesse avant de l'ajuster, sinon tourner en courant freine Inès. L'esquive y est aussi, pas dans l'action `Dash` de Tnua.
- **Demandes ponctuelles** (`fire`, `reload`, `dodge`) : elles restent vraies dans `PlayerIntent` jusqu'au prochain pas de simulation, qui les consomme.
- **Visée** : les tirs partent de l'œil d'Inès (`BodyTuning::eye`) vers le point montré par le centre de l'écran. Le client calcule la direction, la simulation ajoute la dispersion.
- **Animation** : squelette coupé à la taille par deux masques. Les pas de côté sont obtenus par torsion, seulement en visant. `ines.py` replace les bras des poses de visée (`RAISE`, `SUPPORT`, `GRIP`).
- **Caméra près des murs** : les sphères de collision rétrécissent à chaque étape (cou, épaule, recul), sinon la caméra tremble.
- **Visée stable** : en visant, la caméra ne dépend que du regard, sans lissage dans le temps. Corps et lampe suivent alors `ShoulderCamera::focus_point` à chaque image, pas `Facing`, qui avance à 60 Hz et tremble à 144 Hz.

### Survie et niveaux

- **Munitions** : la réserve est ce que contient l'inventaire.
- **Inventaire** : il ne change que par des messages `InventoryRequest`, traités dans `Update` pour fonctionner pendant la pause.
- **Navigation** : deux maillages, refaits quand une porte change. Le Noyé pousse les portes, le Rampant non. Les salles sûres en sont exclues.
- **Sauvegarde** : zones `checkpoints` du niveau, actives au premier passage si aucun ennemi ne traque le joueur. Une seule sauvegarde, stockée derrière `SaveSlot` (fichier `ressac/partie.ron` sur desktop, mémoire sur le web jusqu'à M9).
- **Niveaux** : `assets/levels/*.level.ron`. `game_core` pose la simulation, `game_client/src/level` l'habille. Le champ `next` enchaîne les niveaux : hôpital, rue, avenue. `Passage` transporte santé, sac, blessures de Ressac et mémoire du directeur.
- **Ennemis provisoires** : formes articulées par code (`creatures/`).
- **Formes fixes entre elles** (décor, porte, objet, articulation d'un ennemi) : toujours passer par `InkBatch`, qui les fond par secteur ou par objet. Clarté et lueur vont dans la couleur des sommets. Une pièce dont le matériau change reste à part. Chaque vue d'ombre redessine chaque entité, même hors du cône de vision : la lune voit tout l'étage, une lampe compte six vues, et seules les deux plus proches calculent la leur.
- **Surfaces cachées** : `DepthPrepass` évite d'éclairer et de hachurer ce qu'un mur masque.
- **Synchronisation verticale** : `Fifo` avec 3 images d'avance (`Settings::frame_latency`). Avec 2, la cadence tombait par périodes de 144 à 90-110 images/s sans que la carte graphique soit chargée.
- **Performance** : `main.rs` retire `INDIRECT_FIRST_INSTANCE` (tri des objets sur le processeur, plus rapide ici, à réévaluer au-delà de quelques milliers d'objets) et limite à 6 fils (`MAX_THREADS`). Ne pas revenir dessus sans mesurer.

### Monstre et directeur

- **Simulation** : `monster/encounter.rs` mène le cycle et les attaques, `stance.rs` la posture, `wounds.rs` les plafonds et les marques. `game_client/src/monster` construit le corps à partir de `Stance` : changer un membre dans l'un oblige à changer l'autre.
- **Attaques**, apprises dans l'ordre : gravats lancés (courir), souffle (s'abriter derrière du solide, une voiture ne sert qu'une fois), main abattue (s'écarter). Les branchies s'ouvrent pendant les deux dernières.
- **Camion-citerne** : il blesse Ressac si une main est proche, qu'on tire dessus ou que la main l'écrase.
- **Orientation** : de trois quarts pour que la silhouette se lise, de face pour souffler, sinon sa gueule est derrière les façades. `heading` le fait surgir d'un autre côté que le nord ; les gestes de `pose` sont décrits face au sud puis tournés. `ruins` limite les façades abattues.
- **Arrivée** : dans une zone `reveal`, où la vue est dégagée, ou à la durée maximale du présage.
- **Départ** : tous les joueurs vivants dans l'abri (`haven`), plafond de dégâts ou durée maximale. La sortie n'agit qu'ensuite.
- **Décor fragile** : `Block` a deux versions préparées, intacte et en carcasse (`level/outdoors.rs`).
- **Secousses** : rotation de caméra seulement, `shake.intensity` dans `main.camera.ron`.
- **Directeur** : `Director::decide` est pur, il reçoit une `Situation`, d'où la simulation de 1 000 parties (`tests/director.rs`). Il ne donne qu'un `Cue` à `encounter.rs`. Réglages dans `main.director.ron`.
- **Zones** : le champ `director` d'un niveau déclare chance, nombre d'apparitions, faux présages, lieux à ne pas interrompre (`quiet`) et scénarios. Un scénario exige tous les joueurs vivants dans son `trigger` et un chemin à pied vers chacun de ses `escapes`.
- **Garantie** : porter l'objet `called_by` rend l'apparition due et passe outre le répit de 4 min. Cet objet doit aussi ouvrir la sortie.

### Menus, options et web

- `ui::Overlay` dit quel menu recouvre le jeu. Pour charger depuis un menu, appeler `Curtain::close` (fondu au noir), pas `NextState`.
- Options dans `settings.rs` : `ressac/options.ron` sur desktop, `localStorage` sur le web. `--size`, `--screenshot`, `--bench` et `--act` les ignorent.
- Police Noto Sans réduite au latin : celle de Bevy n'a pas tous les accents.
- `Render Resolution` réduit la 3D seule (`render/scale.rs`), l'interface reste nette.
- **Échap sur le web** rend la souris au navigateur sans prévenir le jeu : `follow_browser` ouvre la pause. Audio et capture de la souris exigent une action de l'utilisateur, le menu titre en tient lieu.
- **Souris lente sous Firefox Wayland** : limite du navigateur, qui tronque les mouvements au pixel. Le jeu ne peut pas la corriger.
- **Lampes sur le web** : WebGL2 limite les couples lampe et tuile d'écran, au-delà une partie de l'image reste noire. `bound_clusters` (`render/post.rs`) fixe une petite grille, sûre jusqu'à 32 lampes par niveau.

### Règles pour la coop future

Modèle prévu : **un joueur héberge et fait autorité**, l'autre se connecte en P2P par WebRTC.

1. La simulation lit `PlayerIntent` (direction de visée comprise), jamais le clavier, la souris ou la caméra.
2. Aucun code de `game_core` ne suppose un joueur unique : pas de `Single<&Player>`, toujours itérer ou cibler par `PlayerId`. Directeur et ennemis raisonnent sur un **ensemble** de joueurs.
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

60 images/s en 1080p sur un GPU de milieu de gamme, soit 16,6 ms. Au plus 12 ennemis actifs. La machine de développement (RTX 4060 Ti, 28 threads) est plus puissante que la cible : garder de la marge. Les niveaux actuels y tournent entre 2 et 7 ms par image en moyenne. Reste à mesurer sur un GPU de milieu de gamme.

## 8. Jalons

Un jalon est terminé quand ses critères sont **vérifiés en lançant le jeu**, pas seulement quand le code compile.

### [x] M0 : Fondations
### [x] M1 : Preuve de style

### [ ] M2 : Inès et les sensations
**Reste à valider par l'utilisateur :** la marche, dont la cadence a été accélérée après son retour (« pâteuse »), la manette, les sons à l'oreille.

**Armes, à traiter** (demandé par l'utilisateur le 2026-12-18) :
- [ ] **Molette pour changer d'arme :** haut et bas pour l'arme précédente et suivante. Q n'est pas intuitif. `swap_weapon` et `next_weapon` ne vont que dans un sens, il faut aussi l'arme précédente.
- [ ] **Tenue du fusil à pompe :** crosse appuyée fermement sur l'épaule pour encaisser le recul, arme à hauteur d'yeux, à deux mains. `ines.py` n'exporte que des animations de pistolet, que le fusil reprend à bout de bras. Il lui faut ses propres poses, y compris visée haute et basse, tir et rechargement.
- [ ] **Animation de changement d'arme :** ranger l'une, sortir l'autre. Aujourd'hui `swap` (`combat/mod.rs`) est instantané. La durée va dans `assets/data/`, la simulation la connaît et empêche de tirer pendant ce temps.
- [ ] **Portes :** Les portes n'ont pas de collision. Bien que ça soit pratique pour éviter d'être coincé, passer au travers est trop étrange. Soit ajouter de la collision, soit imaginer ouvrir la porte jusque contre le mur pour éviter les problèmes
- [ ] **Collectibles :** Retirer les tiroirs. De façon générale, les collectibles doivent être identifiables d'un coup d'oeil plutôt que fouiller le décors, sauf lorsque c'est évident. Les collectibles n'ont pas besoin d'avoir un indicateur au-dessus : on peut profiter de l'aspect monochrome pour colorer différent les collectibles (comment?)

### [ ] M3 : Survie
**Critère :** économiser ses munitions est un vrai choix dans l'étage d'hôpital provisoire.
**Reste à valider par l'utilisateur :** une partie complète en main, la tension et la rareté ressenties (munitions augmentées après son retour), les sons à l'oreille.

### [ ] M4 : Le monstre arrive
**Critères :** le changement de rythme se ressent immédiatement. On peut survivre sans tirer ou prendre un risque pour le blesser. C'est le cœur du jeu : itérer ici avant de produire du contenu.
**Reste à valider par l'utilisateur :** une partie en main, la peur et la lisibilité des attaques, l'équilibrage, les sons du monstre à l'oreille.
**Ensuite :** pistolet de détresse, dont l'usage contre Ressac dépend de cette validation.

### [ ] M5 : Directeur
**Reste à valider par l'utilisateur :** une partie en main, la fréquence ressentie, et l'arrivée au sud de l'avenue, où la silhouette se détache moins car la lune l'éclaire de face.

### [ ] M6 : Assets et niveaux
Kit modulaire, modèle et animations de Ressac, Inès finale avec cheveux longs, modèles définitifs des ennemis (les provisoires ne plaisent pas à l'utilisateur), Cuirassé. Hôpital, rues, métro et port enchaînés avec raccourcis. `avenue.level.ron` est provisoire. Reprendre la première apparition : façade d'hôpital arrachée, au lieu de la rue. Déclarer les rues hautes au directeur : sa simulation les remplace par l'avenue sans garantie.
**Critères :** la partie se parcourt du début jusqu'au port, crédits et licences complets.

**Zones de dégâts, à refaire avec les modèles définitifs** (accord de l'utilisateur). Viser la tête doit être une vraie façon d'économiser ses balles, et la manquer doit en coûter.
- **Constat :** le Noyé a tête x2 et jambes x0,5, mais selon la seule hauteur de l'impact sur une capsule verticale (`take_hits`). Sa tête visible en sort quand il marche (37 cm en avant) : un tir de profil la traverse. De face, la zone est plus large que le crâne. Le bonus se perd pendant son coup et quand il rampe. Le Rampant n'a pas de zone.
- **À faire :** zones attachées à la posture, calculées dans `game_core`, y compris de profil, en attaque et au sol. Son et marqueur propres au tir à la tête.
- **Proposé, à confirmer :** tête x2,5 pour le Noyé (2 balles de pistolet au lieu de 3), une balle dans la tête pour le Rampant. Le test du budget de munitions continue d'ignorer les tirs à la tête.

### [ ] M7 : Face-à-face final
Trois phases, destruction de l'arène, marques des blessures passées, fin et générique.
**Critères :** gagnable avec 0 % comme avec 20 % de dégâts préalables, sans blocage possible par manque de munitions.

### [ ] M8 : Finition
Équilibrage, mixage, optimisation, paquets Linux et Windows. Options restantes : réassignation de toutes les touches, aide à la visée, taille du texte, maintien ou bascule, et accessibilité (section 10).
**Critères :** 30 à 45 min pour une première partie, aucun blocage connu, performance tenue.

### Plus tard
- **M9, web :** `.github/workflows/pages.yml` publie déjà sur GitHub Pages à chaque commit sur `main`. Restent : sauvegarde dans le navigateur, chargement progressif, mesures en WebGL2.
- **Contrôles mobiles** (demandé par l'utilisateur le 2026-12-19) : jouer au doigt, déplacement, regard, visée, tir et actions à l'écran. Ils alimentent `PlayerIntent`, comme le clavier et la manette.
- **M10, coop P2P :** réplication, salon, reconnexion, réanimation, équilibrage à deux.

## 9. Vérification

```
cargo dev                        lance le jeu, Bevy lié dynamiquement
cargo dev -- --scene style       ouvre une scène (hospital, street, avenue, test, style)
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
| `--act <actions>` | Pilote automatique par les vraies entrées : `aim`, `fire`, `turn`, `nod` (caméra haut et bas), `confirm` (valide les menus)... |
| `--look <droite,haut>`, `--spawn <x,z>` | Regard et position de départ |
| `--camera-offset <x,y,z>` | Vue extérieure fixée sur Inès, salle de test |
| `--phase <nom>`, `--cycle <secondes>` | Phase du monstre, ou enchaînement des phases |
| `--skip <secondes>` | Avance l'horloge du directeur et ouvre son panneau |
| `--blend <0..1>` | Palette forcée |

**Exemples**
- Sensation sans clavier : `cargo dev -- --scene test --act aim,fire --frames 6,1 --screenshot <fichier>`
- Situation précise : `cargo dev -- --scene street --phase rampage --spawn 1.2,-46`
- Musique en jeu : `cargo dev -- --scene style --cycle 8`

**À savoir**
- `--bench` : lancer seul et répéter. Une moyenne de 16,67 ms signifie que le compositeur a bridé la cadence. Il coupe la synchronisation verticale : pour une cadence ressentie trop basse, ajouter `--settings player` et regarder les images en retard.
- Essayer des réglages sans toucher au dépôt : pointer `BEVY_ASSET_ROOT` vers un dossier contenant une copie de `assets/`.
- Avec `--scene`, la sauvegarde reste en mémoire. Sinon, changer `XDG_DATA_HOME` l'isole pendant un essai.
- Reproduire les limites du web en natif : `WGPU_SETTINGS_PRIO=webgl2`.
- Raccourcis de dev : F1 phase suivante, F2 palette, F3 panneau du directeur, F4 apparition choisie par le directeur, Maj+F4 faux présage, F12 capture dans `screenshots/`.
- Raccourcis encore souhaités : téléportation, invincibilité, munitions, affichage de la navigation et des collisions.

## 10. Accessibilité et confort

Sous-titres et indications sonores, taille du texte, intensité réglable des secousses et flashs, champ de vision, aide à la visée, maintien ou bascule pour viser et sprinter, palettes pour daltoniens. Aucun flash rapide répété, même pendant le combat final.

## 11. Règles de travail

- Lire ce fichier en entier avant de coder. Avancer **un jalon à la fois** et garder le jeu lançable.
- Code et identifiants en anglais. Textes du jeu **en anglais**, dans `en.locale.ron` : vocabulaire habituel du genre, concis, sans style littéraire (`Open`, `Handgun Ammo`, `Locked`). Une porte verrouillée affiche aussi `Open`, on découvre le verrou en essayant.
- Aucune valeur d'équilibrage en dur : `assets/data/`.
- Pas de `unwrap()` sur des données externes ou des assets. Pas de `unsafe` sans justification écrite.
- Mettre ce fichier à jour quand une décision change, avec la raison. Y garder ce qui sert pour la suite : ni journal de ce qui est vérifié, ni valeurs déjà dans les données.
- Demander à l'utilisateur avant de modifier une décision validée (section 1), d'ajouter un asset payant ou de publier quoi que ce soit.
