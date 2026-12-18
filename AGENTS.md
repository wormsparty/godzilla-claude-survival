# AGENTS.md : jeu de survie / action avec monstre géant

Ce fichier est à la fois le cahier des charges, le plan d'implémentation et les règles de travail pour tout agent ou développeur. **État : M0 et M1 terminés. M2 à M5 réalisés, en attente de validation des sensations par l'utilisateur. M5 a été commencé avant la validation de M4, avec son accord du 2026-12-18. Ne pas commencer M6 sans lui avoir demandé.** Cocher les jalons au fur et à mesure.

Les noms (héroïne, ville, monstre) et les valeurs chiffrées sont des points de départ. Les valeurs doivent vivre dans des fichiers de données, pas dans le code.

## 1. Vision

Survival horror moderne en 3D, vue à la troisième personne par-dessus l'épaule. On incarne **Inès** (nom provisoire), une femme aux cheveux longs, ex-membre d'une unité d'intervention, coincée dans **Valmer**, ville côtière évacuée, de nuit.

Le jeu alterne deux rythmes :

| | Survie (par défaut) | Monstre présent |
|---|---|---|
| Rythme | Le joueur décide : explorer, écouter, compter ses balles | Le monstre décide : courir, s'abriter, saisir une ouverture |
| Espace | Intérieurs étroits, recoins, portes | Le décor s'ouvre, se casse, l'échelle explose |
| Couleur | Bleu pétrole désaturé, encre, crème | Vermillon incandescent |
| Son | Ambiance, silence, bruits lointains | Synthwave rythmée |

**But du jeu :** tuer le monstre, surnommé **Ressac** (nom provisoire). Chaque apparition permet de l'affaiblir un peu, et ces dégâts sont conservés jusqu'au face-à-face final.

**Ton :** sérieux et cool. Pas d'humour parodique ni de répliques qui désamorcent la tension. Le monstre impressionne par sa masse, sa lenteur apparente et les conséquences de ses gestes.

### Décisions validées par l'utilisateur

- Rust, version desktop d'abord. Code compilable en WASM et structure prête pour la coop P2P, sans implémenter ni l'un ni l'autre maintenant.
- Assets **mixtes** : packs libres pour les humanoïdes et leurs animations, scripts Blender pour le monstre et les décors.
- Apparitions **hybrides** : certaines scriptées, d'autres décidées par un directeur.
- Première version complète : **une tranche de 30 à 45 minutes**, avec 3 ou 4 apparitions, puis le combat final.
- Cadre : ville côtière évacuée.

### Hors périmètre pour cette version

Portage web soigné (la publication automatique existe, voir M9), réseau, doublage, monde ouvert, artisanat complexe, niveaux de difficulté multiples, manette à retour haptique avancé.

### Originalité

- L'image de référence (`Untitled-1.png`, signée par son artiste) sert **uniquement** à comprendre le style. Ne jamais la copier dans le dépôt, l'utiliser comme texture ni en reproduire la composition.
- Pas de nom, logo, silhouette reconnaissable, cri ou musique de Godzilla ou de Resident Evil. Inès ne doit pas ressembler à Jill Valentine, et Ressac doit avoir sa propre anatomie (section 5).

## 2. Gameplay de survie

### Boucle

Explorer, trouver une ressource ou une clé, choisir entre combattre, contourner et fuir, revenir en salle sûre, ouvrir un raccourci, avancer.

### Contrôles

| Action | Clavier / souris | Manette |
|---|---|---|
| Déplacement / caméra | WASD (touches physiques, l'utilisateur a un clavier QWERTZ) / souris | Sticks |
| Viser / tirer | Clic droit / clic gauche | LT / RT |
| Recharger | R | X |
| Interagir | E | A |
| Sprint | Maj | L3 |
| Esquive | Espace | B |
| Soin rapide | F | Haut |
| Lampe | L | Bas |
| Changer d'arme | Q | Droite |
| Pause | Échap | Start |
| Inventaire | Tab | Y |

Toutes les touches sont réassignables. La caméra se resserre à la visée et évite les murs. Viser ralentit, et la dispersion diminue quand on reste immobile.

### Ressources

- Inventaire limité à **8 emplacements**, extensible à 12. Pas de coffre : retiré à la demande de l'utilisateur le 2026-12-18.
- Le chargeur et la réserve sont distincts. Le HUD n'affiche les munitions qu'en visant ou en rechargeant.
- Santé en paliers (bon, blessé, critique), lisible sur la posture d'Inès. Pas de régénération.
- Soins : petit bandage, trousse complète. Une seule recette de combinaison : 2 bandages = 1 trousse.
- Armes : pistolet, fusil à pompe, pistolet de détresse (rare, étourdit et sert contre Ressac).
- Pas de couteau ni d'attaque au corps à corps : retiré à la demande de l'utilisateur le 2026-12-18.
- Tirer avec un chargeur vide lance le rechargement. Le clic à vide ne s'entend que s'il ne reste aucune munition.
- Budget visé : assez de munitions pour tuer **environ 60 %** des ennemis, en comptant 60 % de balles de pistolet au but. Les 40 % restants se contournent ou se fuient.
- Ajustement discret : les conteneurs aléatoires peuvent favoriser ce qui manque, dans des bornes fixes. Les objets visibles posés dans le niveau ne changent jamais.

### Ennemis

| Ennemi | Comportement | Réponse attendue |
|---|---|---|
| **Noyé** | Lent, encaisse, se relève parfois | Viser les jambes, économiser, contourner |
| **Rampant** | Rapide, fragile, murs et plafonds, réagit au bruit | Écouter, tir court au fusil |
| **Cuirassé** | Rare, blindé de face, charge | Éviter, ou exposer son dos |

Perception par vue et ouïe (tir, course, verre). États : repos, enquête, poursuite, attaque, étourdi, mort. Toute attaque est annoncée par un son et une pose lisibles. Aucune apparition d'ennemi dans le champ de vision ou à moins de 8 m, sauf séquence scriptée.

### Sauvegarde

**Points de contrôle automatiques aux moments majeurs**, décidé par l'utilisateur le 2026-12-18 « pour l'instant » : salle sûre, étape clé d'un niveau, avant chaque apparition scriptée, après le départ du monstre, avant le combat final. Jamais pendant une apparition. La sauvegarde contient la graine aléatoire et l'état du directeur.

## 3. Le monstre

### Cycle d'une apparition

`Dormant → Omen → Arrival → Rampage → Retreat → Dormant`

1. **Omen** (10 à 25 s) : vibrations, poussière, alarmes de voitures, ennemis ordinaires qui fuient. La couleur n'a pas encore changé.
2. **Arrival** (3 à 6 s) : révélation, bascule de palette sur un impact, entrée de la musique. Contrôle conservé dès que possible.
3. **Rampage** (90 à 180 s) : fuite, abris, dangers, 1 à 3 fenêtres pour le blesser.
4. **Retreat** (8 à 15 s) : il repart pour une raison visible (blessure, mer, effondrement). Couleur et musique retombent. Le calme doit sembler suspect.

### Répartition

| Moment | Type | Idée |
|---|---|---|
| Sortie de l'hôpital | Scripté | Une façade est arrachée, première révélation de son échelle |
| Rues ou retour en arrière | Directeur, 1 garantie | Poursuite de rue en rue, ou œil derrière les fenêtres |
| Station de métro | Scripté | Le plafond cède, fuite dans le tunnel inondé |
| Rues hautes ou accès au port | Directeur, 1 possible | Passage au loin qui peut dégénérer |
| Port | Scripté | Face-à-face final |

### Directeur

- Évalue toutes les 5 s une **probabilité croissante** depuis la dernière apparition, modulée par la tension récente, la santé, les ressources et la zone.
- Conditions strictes : zone compatible, au moins 4 min depuis la dernière apparition, aucune salle sûre, aucune énigme ni cinématique en cours, chemin de fuite valide.
- Peut produire de **faux présages** (tremblement sans suite), au plus 2 par partie.
- Garantit l'apparition obligatoire avant l'entrée du métro si le hasard ne l'a pas déclenchée.
- Chaque zone déclare ses scénarios compatibles dans les données. Le directeur choisit parmi eux et **n'improvise jamais** un emplacement.
- Tirage à partir d'une graine reproductible, avec journal des décisions en mode debug.

### L'affaiblir

Le blesser est une **opportunité risquée, jamais une obligation** pour survivre.

- **Environnement**, source principale : camion-citerne, grue, ligne à haute tension, harpon du port.
- **Points faibles** : branchies lumineuses ouvertes après certaines attaques. Les balles y comptent, ailleurs elles ricochent avec un retour clair.
- Une blessure importante laisse une **marque visible et permanente** (crête brisée, œil éteint) et modifie légèrement le combat final.

Règle de dégâts de départ :

```
hp_max                      = 10_000
plafond par apparition      = 500     (5 %)
plafond total avant la fin  = 2_000   (20 %)
hp au combat final          = hp_max - dégâts cumulés    (donc >= 80 %)
```

Les dégâts sont conservés mais ne représentent qu'une petite part du total. Une partie sans aucun dégât infligé doit rester gagnable.

### Combat final au port (8 à 10 min)

1. **Survivre** : quais balayés, conteneurs projetés, apprentissage des attaques.
2. **Piéger** : activer grue, harpon et alimentation électrique pendant qu'il détruit l'arène.
3. **Achever** : il est à terre, à portée, et Inès termine à pied. Retour au silence et à l'aube.

Le jeu fournit un minimum de munitions renouvelables dans l'arène pour éviter tout blocage.

### Contraintes techniques

- Hauteur visée : **environ 55 m**. Pieds et mains sont des corps cinématiques, pas une simulation physique complète.
- Attaques par volumes explicites, synchronisés avec l'animation et annoncés par une ombre, un son ou une zone.
- Destruction **pré-découpée** : on remplace un bâtiment intact par des morceaux préparés. Pas de fracture en temps réel.
- Tester que la caméra cadre bien Ressac sans masquer Inès ni provoquer de nausée.

## 4. Direction artistique

Rendu non photoréaliste de type **affiche sérigraphiée à l'encre**. Ce que l'on retient de la référence :

1. **Aplats** de 3 ou 4 couleurs par scène, sans dégradés réalistes.
2. **Masses noires** dominantes : l'ombre est une forme.
3. **Hachures** d'encre qui suivent le volume et se densifient dans l'ombre.
4. **Trame de points** discrète dans les demi-teintes.
5. **Contours** irréguliers, avec un liseré de la couleur d'ambiance autour des silhouettes sombres.
6. **Fond graphique** : ciel uni, grand disque clair de lune, silhouette à contre-jour.

### Palettes (données, réglables)

| Rôle | Survie | Monstre |
|---|---|---|
| Encre | `#0B0F12` | `#120805` |
| Ombre colorée | `#1D3A43` | `#6E1F14` |
| Ambiance / ciel | `#3F6B73` | `#FF4A1C` |
| Lumière | `#E9E4CF` | `#FFF1C9` |

- **Le vermillon est réservé au monstre.** Il n'apparaît nulle part ailleurs : ni sang, ni interface, ni objets.
- **Repères des objets à ramasser** : ton `light` de la palette en cours, en aplat, sans couleur dédiée. Choisi par l'utilisateur le 2026-12-18 après essai de jaunes, de rouges et de roses. À adapter si un cas se lit mal.
- Les objets ramassables et ennemis doivent rester lisibles dans les deux palettes.
- La bascule se fait en 0,3 à 0,6 s, par exemple comme une encre qui se répand depuis le monstre. Le retour prend 6 à 10 s.
- La couleur n'est jamais le seul signal : elle s'accompagne toujours du son, du motif de trame et du comportement du monde.

### Pipeline de rendu

1. **Matériau `InkMaterial`** (extension du matériau standard) : lumière quantifiée en 3 bandes, choix de couleur dans la palette, hachures par texture de type tonal art map.
2. **Hachures ancrées à la surface** : UV orientées pour les personnages, triplanaire en espace objet pour les décors. Pas de hachures en espace écran, qui glissent quand la caméra bouge.
3. **Contours** : post-traitement par détection sur la profondeur et les normales, épaisseur modulée par du bruit stable. Coque inversée en complément pour Inès et Ressac si nécessaire.
4. **Palette globale** : une ressource `PaletteBlend` (0 à 1) lue par la passe finale et l'interface.
5. **Finition** : trame, grain de papier léger. Anticrénelage à valider avec les traits fins.

**Décision prise en M1 :** `InkMaterial` n'écrit pas une couleur mais un *ton* (0 encre, 1 ombre, 2 ambiance, 3 lumière), la profondeur et la normale, dans une cible flottante. La passe `InkPost` trace les contours et traduit les tons en couleurs. Raisons : la bascule de palette peut se répandre à l'écran sans toucher aux matériaux, et aucune prépasse n'est nécessaire. Conséquences :

- Tout objet 3D vu par la caméra du monde doit utiliser `InkMaterial`. Un `StandardMaterial`, un gizmo ou une particule transparente donnerait des couleurs absurdes : utiliser une seconde caméra, ou des formes opaques encrées.
- Les intensités des lumières sont des valeurs graphiques (autour de 1), pas des lux ni des lumens.
- Les shaders sont en WESL, le format de Bevy 0.20. Tous les réglages sont dans `assets/data/main.style.ron`.

## 5. Assets

| Élément | Source | Remarques |
|---|---|---|
| Inès | Base humanoïde libre, modifiée (Quaternius, CC0), par `tools/blender/ines.py` | Cheveux longs attachés bas ou lâchés, par mèches géométriques. 6 à 10 os secondaires avec physique simple, sans simulation de brins |
| Ennemis | Bases libres, modifiées | Squelette partagé avec Inès autant que possible |
| Animations humanoïdes | Packs libres (Quaternius, CC0), reportées par le même script | Locomotion, visée, rechargement, coups, blessée, esquive, mort |
| Ressac | Script Blender | Voir ci-dessous |
| Décors | Scripts Blender, kit modulaire | Grille de 2 m, pièces réutilisables |
| Textures d'encre | Générées par script | Hachures, trame, bruit |
| Effets sonores | Bibliothèques libres et synthèse | Synthèse par `tools/audio/sfx.py`, `survival.py` et `monster.py`, pistolet enregistré par `tools/audio/gunshot.py` (CC0) et `handling.py` (CC0 et CC-BY) |
| Musique | Synthèse par `tools/audio/music.py`, provisoire | Voir section 6. L'utilisateur pourra la remplacer |

**Anatomie de Ressac :** créature marine bipède et voûtée, bras très longs, crête dorsale en lames de corail, branchies lumineuses sur le cou et les flancs, queue en éventail, tête étroite sans ressemblance avec un T. rex.

Règles :

- Format glTF binaire (`.glb`), 1 unité = 1 m, Y vers le haut.
- **Vérifier la licence avant chaque import** et inscrire source, auteur, licence et modifications dans `assets/CREDITS.md`. Préférer CC0, accepter CC-BY. Refuser NC, ND et licence absente. Attention aux packs qui interdisent la redistribution des fichiers bruts dans un dépôt public.
- Les scripts Blender sont versionnés et relançables en ligne de commande. Leur sortie `.glb` est versionnée aussi.
- Tout système doit d'abord fonctionner avec des **formes provisoires**. Aucun jalon de gameplay n'attend un asset final.

## 6. Audio

- **Survie** : nappes graves, vent, mer, métal, longs silences. Pas de mélodie continue.
- **Monstre** : synthwave / retrowave d'environ 110 à 125 BPM, basse en arpège, caisse claire à réverbération coupée, nappes analogiques.
- Musique en **pistes synchronisées** (batterie, basse, arpège, lead, tension), mixées selon l'intensité : poursuite, abri, fenêtre d'attaque, retraite.
- Les transitions se calent sur la mesure. Un son d'impact masque l'attente à l'arrivée.
- Le combat final développe le même thème. Retour au silence à la mort de Ressac.
- Les sons d'ennemis sont spatialisés et restent prioritaires dans le mixage.

**Musique du monstre, décisions prises au début de M4 :**

- Cinq pistes (`music_drums`, `bass`, `arp`, `lead`, `tension`) de 16 mesures à 117,6 BPM, plus `music_impact`. À ce tempo, un temps dure exactement 22 500 échantillons.
- `game_client/src/audio/music.rs` lit `MonsterPhase` et applique les mixages de `main.music.ron`. L'arrivée relance le thème sur son premier temps, les autres entrées attendent la mesure.
- Toutes les pistes jouent en permanence, même muettes. Kira peut les lancer dans deux blocs audio différents : `align` mesure l'écart et le rattrape.
- **Remplacer la musique** : garder les mêmes noms de fichiers et une longueur identique pour toutes les pistes, puis reporter tempo et nombre de mesures dans `main.music.ron` et dans le test `bars_follow_the_generated_files`.
- Pendant `Rampage`, `Encounter.mood` choisit le mixage : `shelter` (souffle), `opening` (branchies ouvertes), sinon la poursuite.

## 7. Architecture technique

### Pile

Versions stables relevées sur crates.io le 2026-12-16. Toutes celles du tableau ciblent Bevy 0.20, sauf mention contraire.

| Besoin | Choix | Version |
|---|---|---|
| Moteur | `bevy` | 0.20.1 |
| Physique | `avian3d` | 0.8.0 |
| Contrôleur de personnage | `bevy-tnua` | 0.33.2 |
| Entrées | `leafwing-input-manager` | 0.22.0 |
| Navigation | `vleue_navigator` (ou `bevy_landmass` 0.13.0) | 0.17.0 |
| Audio | `bevy_kira_audio` | 0.27.1 |
| Chargement | `bevy_asset_loader` | 0.28.1 |
| Réseau, **plus tard** | `bevy_replicon` | 0.45.11 |
| Transport P2P, **plus tard** | WebRTC, par exemple `matchbox` | `bevy_matchbox` 0.15.0 cible encore Bevy 0.19 |

- Validé en M0 : toute la pile compile ensemble, et `cargo check` passe en WASM. L'exécution dans un navigateur n'a pas été testée.
- `bevy-tnua-avian3d` impose la feature `debug-plugin` d'Avian : `bevy_render` est donc compilé avec `game_core`, mais jamais démarré par lui. Ne pas s'en servir dans `game_core`.
- Versionner `Cargo.lock`. Ne pas changer de version de Bevy au milieu d'un jalon.
- L'API de Bevy change à chaque version : consulter la documentation de la **version installée** plutôt que sa mémoire.
- Avant d'ajouter une dépendance : est-elle compatible WASM, maintenue, et vraiment utile ?

### Organisation

```
Cargo.toml                 workspace
crates/
  game_core/               simulation, sans rendu ni audio ni fenêtre
    src/{player,combat,inventory,enemies,monster,director,interaction,level,save}/
  game_client/             présentation : rendu, caméra, animation, audio, UI, entrées
    src/{render,camera,animation,audio,ui,input,platform}/
  game_app/                binaire, assemble les plugins
assets/
  data/                    équilibrage, objets, ennemis, rencontres (RON)
  models/ textures/ audio/ shaders/ levels/
  CREDITS.md
tools/{blender,audio}/     scripts de génération
```

`game_core` ne dépend **jamais** de `game_client`. Chaque domaine est un plugin Bevy. Ne pas créer de crate réseau vide : elle viendra avec la coop.

### Flux

```
périphériques → PlayerIntent → game_core (FixedUpdate, 60 Hz) → état + événements → game_client
```

États applicatifs : `Boot`, `MainMenu`, `Loading`, `InGame`, `GameOver`, `Ending`. La phase du monstre est une ressource de simulation distincte, `MonsterPhase`. Rendu et audio la **lisent** pour changer de palette et de musique, et ne la modifient jamais.

### Joueur : décisions prises en M2

- **Faire apparaître un joueur** : poser `PlayerId` et un `Transform`. `game_core` ajoute corps, arme et contrôleur ; `game_client` ajoute le modèle.
- **Virages** : `steer` fait pivoter la vitesse (`pivot_speed`) avant de l'ajuster. Sans cela, tourner la caméra en courant freinait Inès. Le test `turning_does_not_break_a_sprint` le garantit.
- **Esquive** : vitesse imposée dans `steer`, et non l'action `Dash` de Tnua, pour régler durée et rétablissement dans les données. Tnua ne gère que l'appui au sol.
- **Demandes ponctuelles** (`fire`, `reload`, `dodge`) : elles restent vraies dans `PlayerIntent` jusqu'au prochain pas de simulation, qui les consomme. Une pression brève n'est donc jamais perdue.
- **Visée** : les tirs partent de l'œil d'Inès (`BodyTuning::eye`), vers le point montré par le centre de l'écran. Le client calcule la direction, la simulation ajoute la dispersion.
- **Animation** : squelette coupé à la taille par deux masques, jambes tournées vers le déplacement et buste vers l'arme. Le pack n'a pas de pas de côté : ils sont obtenus par cette torsion. Elle ne sert qu'en visant, sinon le corps entier se tourne. `ines.py` exporte des clés linéaires et lisse les jambes des cycles de marche et de course, dont le genou sautait d'une clé à l'autre.
- **Caméra près des murs** : les sphères de collision rétrécissent à chaque étape (cou, épaule, recul), sinon la suivante part au contact du mur et la caméra tremble. Elle sonde aussi quelques degrés de chaque côté pour se rapprocher à l'avance. Le test `turning_in_a_corridor_is_steady` le garantit.
- **Visée stable** : en visant, la position de la caméra ne dépend que du regard, sans lissage dans le temps. Sinon la vue glissait encore de 30 cm après l'arrêt de la souris près d'un mur. Le test `the_aimed_view_stops_with_the_mouse` le garantit.
- **Corps et lampe en visant** : ils suivent la caméra à chaque image (`ShoulderCamera::focus_point`), pas `Facing`, qui avance à 60 Hz et tremblait sur l'écran à 144 Hz de l'utilisateur.
- **Prise du pistolet** : `ines.py` replace les bras des poses de visée (`RAISE`, `SUPPORT`, `GRIP`), crosse dans la paume et main gauche refermée.
- **Tirs** : aucun écho artificiel dans les fichiers sonores, il sonnait comme un tir dans un tuyau. Deux séries issues de vrais lieux, intérieur et plein air, choisies par la ressource `Acoustics` : chaque niveau doit la fixer.
- **Réglages** : `main.player.ron`, `main.weapons.ron`, `main.camera.ron`, `default.bindings.ron` et `ines.character.ron`. `loading.rs` les publie comme ressources à la sortie du chargement.

### Survie : décisions prises en M3

- **Munitions** : la réserve est ce que contient l'inventaire. `Arsenal` n'existe plus.
- **Inventaire** : il ne change que par des messages `InventoryRequest`, traités dans `Update` pour fonctionner pendant la pause.
- **Navigation** : deux maillages, refaits quand une porte change. Le Noyé pousse les portes, le Rampant non. Les salles sûres en sont exclues.
- **Sauvegarde** : chaque niveau déclare ses `checkpoints`, des zones qui enregistrent à leur premier passage. Elles attendent qu'aucun ennemi ne traque le joueur. Une seule sauvegarde, que le premier point de contrôle d'une nouvelle partie remplace.
- **Écran titre** : `New Game`, `Load Game`, `Options`, `Quit`. `Load Game` est présélectionné s'il y a une sauvegarde, grisé sinon. `SaveSlot` cache le stockage : fichier `ressac/partie.ron` du dossier de données sur desktop, mémoire sur le web jusqu'à M9.
- **Niveaux** : `assets/levels/*.level.ron` décrit murs, portes, meubles, lampes, objets et ennemis. `game_core` pose la simulation, `game_client/src/level` l'habille.
- **Ennemis provisoires** : formes articulées par code (`creatures/`), en attendant M6. Un corps collé à la caméra est masqué.
- **Décors fixes** : toujours passer par `InkBatch`, qui les fond par matériau et par secteur. Une lampe à ombres redessine six fois chaque entité. Seules les deux plus proches calculent la leur.
- **Tri des objets visibles sur le processeur** : `main.rs` retire la capacité `INDIRECT_FIRST_INSTANCE`. La préparation par le GPU, vue par vue, prenait 7 ms par image dans l'hôpital, avec des pointes au-delà de 10 ms, contre moins de 4 ms sans elle. À réévaluer si un niveau dépasse quelques milliers d'objets.
- **Fils d'exécution** : 6 au plus (`MAX_THREADS`). Avec les 28 de la machine, l'image prenait 24 ms au lieu de 7.
- **Menus** : `ui::Overlay` dit quel menu recouvre le jeu. Leurs touches sont fixes, la réassignation reste à faire en M8.
- **Police** : Noto Sans réduite au latin. Celle de Bevy n'a pas tous les accents.
- **Reporté** : le pistolet de détresse, voir M4.

### Monstre : décisions prises en M4

- **Rue** : `street.level.ron` suit l'hôpital (champ `next`). Santé, sac, blessures de Ressac et mémoire du directeur passent par la ressource `Passage`. L'entrée de la rue est un point de contrôle.
- **Simulation** : `monster/encounter.rs` mène le cycle et les attaques, `stance.rs` la posture, `wounds.rs` les plafonds et les marques. `game_client/src/monster` construit le corps à partir de `Stance` : changer un membre dans l'un oblige à changer l'autre.
- **Trois attaques**, apprises dans l'ordre : gravats lancés (courir), souffle (s'abriter derrière du solide, une voiture ne sert qu'une fois), main abattue (s'écarter). Les branchies s'ouvrent pendant les deux dernières.
- **Camion-citerne** : il blesse Ressac si une main est proche, qu'on tire dessus ou que la main l'écrase.
- **Orientation** : de trois quarts pour que la silhouette se lise, de face pour souffler. Sinon sa gueule est derrière les façades, qui abritent la moitié de la rue.
- **Arrivée** : le présage ne s'achève que si un joueur est dans une zone `reveal`, où la vue est dégagée, ou à la durée maximale.
- **Fin** : il repart quand tous les joueurs vivants sont dans l'abri (`haven`), au plafond de dégâts ou après 150 s. La sortie n'agit qu'ensuite.
- **Décor fragile** : `Block` a deux versions préparées, intacte et en carcasse (`level/outdoors.rs`).
- **Secousses** : rotation de caméra seulement, réglées par `shake.intensity` dans `main.camera.ron`, 0 pour les supprimer.

### Directeur : décisions prises en M5

- **Décision pure** : `Director::decide` ne touche pas au monde, il reçoit une `Situation`. C'est ce qui permet de simuler 1 000 parties en 0,3 s (`tests/director.rs`). `monster/encounter.rs` garde tout le déroulé ; le directeur lui donne seulement un `Cue`.
- **Zones** : le champ `director` d'un niveau déclare chance, nombre d'apparitions, faux présages, lieux à ne pas interrompre (`quiet`) et scénarios. Un scénario exige tous les joueurs vivants dans son `trigger` et un chemin à pied vers chacun de ses `escapes`.
- **Garantie** : porter l'objet `called_by` rend l'apparition due. Elle passe alors outre le répit de 4 min, sinon un joueur rapide attendrait devant la sortie. Cet objet doit aussi ouvrir la sortie (test).
- **Horloge** : elle n'avance qu'au calme. Les apparitions scriptées remettent aussi le répit à zéro.
- **Faux présages** : au plus 2 par partie, et possibles dès l'hôpital.
- **Orientation** : `heading` permet à Ressac de surgir d'un autre côté que le nord. Les gestes de `pose` sont décrits face au sud puis tournés. `ruins` limite les façades qu'il abat.
- **Avenue** : `avenue.level.ron`, provisoire, suit la rue. Il y vient du nord ou du sud. Le métro et les rues hautes attendent M6 ; la simulation remplace les rues hautes par l'avenue sans garantie.
- **Réglages** : `main.director.ron`.

### Options : décisions prises le 2026-12-18

- Demandées par l'utilisateur avant M8. Ouvertes depuis le titre et la pause, elles agissent aussitôt. Restent pour M8 : réassignation des touches, aide à la visée, taille du texte, maintien ou bascule.
- **Plein écran** par défaut sur desktop. F11, Alt+Entrée ou Ctrl+Entrée le changent, aussi dans le navigateur, qui ne l'accorde que sur un geste.
- **`Render Resolution`** réduit la 3D seule (`render/scale.rs`), l'interface reste nette. Wayland ne laisse pas un jeu changer le mode de l'écran.
- **Volumes** : `audio/volume.rs` pose un gain par canal, `Music` et `Effects`. Ne pas utiliser `set_volume` de `bevy_kira_audio`, qui écrase le volume propre à chaque son. Ne pas jouer de son sur le canal `Audio`, qui échappe aux réglages.
- **Stockage** : `settings.rs`, fichier `ressac/options.ron` sur desktop, `localStorage` sur le web. `--size`, `--screenshot`, `--bench` et `--act` les ignorent et ouvrent une fenêtre ordinaire.
- **Souris sur le web** : Firefox sous Wayland tronque chaque mouvement au pixel entier quand la souris est capturée. Mesuré avec Firefox 162 : 400 pas de 0,7 px donnent 0, contre 280 dans Chromium ou dans Firefox en X11. Les données sont perdues avant la page, le jeu ne peut pas les retrouver. `web/index.html` demande les mouvements bruts (`unadjustedMovement`), refusés sous Linux par les deux navigateurs, puis se replie sur la capture ordinaire.
- **Lampes sur le web** : WebGL2 limite à 16 384 les couples lampe et tuile d'écran. Au-delà, le bas droit de l'image restait noir une image sur deux. `bound_clusters` (`render/post.rs`) fixe une petite grille, sûre jusqu'à 32 lampes par niveau, marge comprise (test `no_level_can_overflow_the_small_grid`). Pour reproduire les limites du web en natif : `WGPU_SETTINGS_PRIO=webgl2`.
- **Fondu au noir** : `ui/curtain.rs` ferme l'écran avant de charger, affiche `Loading`, puis se rouvre en jeu. Pour charger depuis un menu, appeler `Curtain::close`, pas `NextState`.
- **Échap sur le web** rend la souris au navigateur sans prévenir le jeu : `follow_browser` ouvre alors la pause.

### Règles pour la coop future

Modèle prévu : **un joueur héberge et fait autorité**, l'autre se connecte en P2P par WebRTC. C'est plus adapté à un jeu contre l'environnement qu'un rollback, qui exigerait une physique déterministe.

1. La simulation lit `PlayerIntent`, jamais le clavier, la souris ou la caméra. La direction de visée fait partie de l'intention.
2. Aucun code de `game_core` ne suppose un joueur unique : pas de `Single<&Player>`, toujours itérer ou cibler par `PlayerId`.
3. Inventaire, santé et intentions sont des composants **par joueur**.
4. Ennemis, objets et portes portent un identifiant stable (`NetId`), pas seulement une `Entity`.
5. Les changements d'état importants passent par des événements explicites et sérialisables : dégâts, ramassage, ouverture, phase du monstre.
6. Tout hasard de simulation vient de la ressource `GameRng`, à graine.
7. La pause est une demande que la simulation peut refuser. En solo elle fige le jeu, en coop elle ne le pourra pas.
8. Le directeur et les ennemis raisonnent sur un **ensemble** de joueurs.

### Règles pour le WASM futur

1. `game_core` et `game_client` doivent passer `cargo check --target wasm32-unknown-unknown` **à chaque jalon**.
2. Pas de `std::fs`, `std::thread`, `std::net` ni `std::time::Instant` hors de `platform/`. Utiliser l'`AssetServer`, les tâches Bevy et `Time`.
3. Sauvegardes derrière un trait `SaveStorage` : fichiers sur desktop, stockage du navigateur plus tard.
4. Cible web : **WebGL2**, décidé avec l'utilisateur le 2026-12-18 à la place de WebGPU, encore désactivé par défaut dans Firefox sous Linux. Limites sur le web : pas de compute shader ni de storage buffer, une seule lumière directionnelle à une cascade, une seule lampe ponctuelle à ombres, et pas d'ombre pour la lampe torche quand la lune en projette (`render::WEBGL2`). Tout effet qui en demande plus doit pouvoir être désactivé.
5. Sur le web, l'audio et la capture de la souris exigent une action de l'utilisateur : le menu titre en tient lieu.
6. Surveiller le poids des assets : objectif de 150 Mo au total.

### Performance

60 images/s en 1080p sur un GPU de milieu de gamme, budget de 16,6 ms. Au plus 12 ennemis actifs. La machine de développement (RTX 4060 Ti, 28 threads) est plus puissante que la cible : garder de la marge.

## 8. Jalons

Un jalon est terminé quand ses critères sont **vérifiés en lançant le jeu**, pas seulement quand le code compile.

### [x] M0 : Fondations
Dépôt git, workspace, plugins vides, états, commandes de vérification, profil de compilation rapide (`lld`, liaison dynamique de Bevy en dev). Scène test avec sol, lumière et capsule.
**Critères :** la fenêtre s'ouvre, les tests passent, `cargo check` WASM passe avec **toute** la pile choisie. Remplacer ici toute dépendance qui bloque.

### [x] M1 : Preuve de style (monde et monstre validés par l'utilisateur le 2026-12-18)
`InkMaterial`, contours, hachures, trame, ciel avec disque lunaire, deux palettes et leur transition, sur des formes simples et une silhouette géante provisoire.
**Critères :** hachures stables quand la caméra bouge, transition convaincante, 60 images/s. **Montrer des captures à l'utilisateur avant de continuer :** c'est le principal risque artistique.
**Mesuré (RTX 4060 Ti, 1080p, build de dev) :** 60 images/s, cadence imposée par le compositeur, pour environ 3,5 ms de GPU par image. À remesurer sur un GPU de milieu de gamme.

### [ ] M2 : Inès et les sensations
Déplacement, sprint, esquive, caméra d'épaule, visée, tir, rechargement, clavier et manette, via `PlayerIntent`. Premier modèle humanoïde et mélange d'animations.
**Critères :** viser et tirer est agréable dans une salle de test, la caméra ne traverse pas les murs.
**Vérifié le 2026-12-18 :** déplacement, esquive, tir et rechargement testés sans fenêtre (dont à deux joueurs), caméra balayée sur 6 000 images autour d'un pilier sans entrer dans un mur, captures en jeu. Salle de test, 1080p, RTX 4060 Ti, build de dev : 4,8 ms par image en moyenne, 5,8 ms au 99e centile.
**Retour de l'utilisateur du 2026-12-18 (clavier et souris) :** gameplay globalement bon, viseur a priori corrigé, marche « pâteuse ». La cadence passe de 119 à 151 pas par minute, celle du sprint de 130 à 151 (test `steps_keep_up_with_the_speed`).
**Reste à valider :** la nouvelle marche, la manette, et le rendu des sons à l'oreille. Cocher M2 ensuite.
**Reporté à M6 :** cheveux plus longs avec os secondaires, la coupe actuelle s'arrête au-dessus des épaules et elle est rigide.

### [ ] M3 : Survie
Santé, inventaire, coffre, objets, portes et clés, Noyé et Rampant, navigation, perception, salle sûre, sauvegarde, HUD.
**Critères :** boucle complète sur un étage d'hôpital provisoire, où économiser ses munitions est un vrai choix.
**Vérifié le 2026-12-18 :** étage parcouru du départ à la sortie par une simulation sans fenêtre, munitions suffisantes pour 50 à 70 % des ennemis (test), sauvegarde aller-retour. En jeu, par captures : ramassage, soin, coffre, sauvegarde, reprise, mort puis reprise, écran de fin, Noyé et Rampant. Hôpital, 1080p, RTX 4060 Ti, build de dev : 4,4 à 6,8 ms par image en moyenne, 5 à 11 ms au 99e centile, hors essais calés sur 60 Hz par le compositeur.
**Retours de l'utilisateur du 2026-12-18 :** repères d'objets, course en virage, immeubles flottants et textes corrigés. La barre noire en bas à droite, propre au web, venait des tuiles de lumière (voir « Lampes sur le web »), et non de la bande sombre des murs retirée d'abord. Les ennemis ne lui plaisent pas : modèles définitifs en M6. Coffre jugé inutile, retiré. Munitions jugées trop rares : avec 60 % de balles au but, l'étage ne couvrait que 52 % des ennemis. Il en couvre 64 %.
**Reste à valider :** une partie complète manette ou clavier en main, la tension et la rareté ressenties, le rendu des sons à l'oreille. Cocher M3 ensuite.

### [ ] M4 : Le monstre arrive
Ressac provisoire à l'échelle, cycle complet, palette et musique synchronisées, une apparition scriptée jouable, points faibles, opportunité environnementale, dégâts persistants.
**Critères :** le changement de rythme se ressent immédiatement. On peut survivre sans tirer ou prendre un risque pour le blesser. **Validation de l'utilisateur.** C'est le cœur du jeu : itérer ici avant de produire du contenu.
**Vérifié le 2026-12-18 :** par simulation sans fenêtre, rue survivable sans tirer sur 6 graines, souffle arrêté par un abri, branchies, camion, plafond de 500, deux joueurs. En jeu, par captures : présage, arrivée (16:9 et 21:9), les trois attaques, explosion, abri, départ, passage depuis l'hôpital. Rue, RTX 4060 Ti, build de dev : 2,9 à 3,1 ms par image en moyenne, 4,1 à 4,5 ms au 99e centile ; 3,8 et 5,1 ms en 3440×1440.
**Reste à valider :** une partie manette ou clavier en main, la peur et la lisibilité des attaques, l'équilibrage, et tous les sons du monstre à l'oreille. Cocher M4 ensuite.
**Reporté :** pistolet de détresse, dont l'usage contre Ressac dépend de cette validation. L'apparition a lieu dans la rue et non par une façade d'hôpital arrachée, à reprendre en M6 avec les décors définitifs.

### [ ] M5 : Directeur
Probabilités, conditions, faux présages, apparition garantie, scénarios par zone, journal et outils de debug.
**Critères :** sur 1 000 parties simulées sans rendu, les garanties et plafonds sont toujours respectés, et les moments d'apparition varient.

**Vérifié le 2026-12-18 :** sur 1 000 parties simulées, une apparition exactement dans l'avenue (en moyenne à 283 s, écart type 115 s, 72 % par la garantie), au plus une sur les hauteurs (47 % des parties), 0 à 2 faux présages. Sans fenêtre : les deux scénarios survivables sans tirer sur 6 graines chacun, garantie, faux présage, deux joueurs, sauvegarde. En jeu, par captures : apparition tirée au sort, arrivée au nord et au sud, panneau. Avenue, RTX 4060 Ti, build de dev : 1,8 ms par image en moyenne, 2,1 ms au 99e centile ; 2,5 et 3,0 ms en 3440×1440.
**Reste à valider :** une partie en main, la fréquence ressentie, et l'arrivée au sud : la lune l'y éclaire de face et sa silhouette se détache moins qu'au nord.

### [ ] M6 : Assets et niveaux
Kit modulaire, modèle et animations de Ressac, Inès finale avec cheveux, ennemis, Cuirassé. Hôpital, rues, métro et port enchaînés avec raccourcis.
**Critères :** la partie se parcourt du début jusqu'au port, crédits et licences complets.

### [ ] M7 : Face-à-face final
Trois phases, destruction de l'arène, marques des blessures passées, fin et générique.
**Critères :** gagnable avec 0 % comme avec 20 % de dégâts préalables, sans blocage possible par manque de munitions.

### [ ] M8 : Finition
Équilibrage, mixage, menus, options, accessibilité, optimisation, paquets Linux et Windows.
**Critères :** 30 à 45 min pour une première partie, aucun blocage connu, performance tenue.

### Plus tard
- **M9, web :** publication anticipée à la demande de l'utilisateur : `.github/workflows/pages.yml` construit et publie sur GitHub Pages à chaque commit sur `main`, avec la page `web/index.html`. Restent : stockage navigateur, chargement progressif, mesures de performance en WebGL2.
- **M10, coop P2P :** réplication, salon, reconnexion, réanimation, équilibrage à deux.

## 9. Vérification

Les alias sont dans `.cargo/config.toml` :

```
cargo dev                        lance le jeu, Bevy lié dynamiquement
cargo dev -- --scene style       ouvre une scène (test, style)
cargo fmt --all --check
cargo lint                       clippy, avertissements refusés
cargo test --workspace
cargo wasm                       vérifie game_core et game_client en WASM
```

- `game_core` se teste **sans fenêtre** (`MinimalPlugins`) : dégâts et plafonds, inventaire, transitions du monstre, directeur, sauvegarde aller-retour.
- Test de préparation coop : certaines simulations tournent avec **deux joueurs** pilotés par des intentions artificielles.
- Options de lancement en dev : `--scene <nom>` (`hospital`, `street`, `avenue`, `test`, `style`), `--seed <n>`, `--threads <n>`, `--screenshot <fichier>`, `--bench <images>` (donne aussi le temps GPU par passe), `--phase <nom>`, `--skip <secondes>` (avance l'horloge du directeur et ouvre son panneau), `--cycle <secondes>` (enchaîne les phases du monstre), `--blend <0..1>`, `--camera-offset <x,y,z>` (dans la salle de test : vue extérieure fixée sur Inès), `--frames <n,écart>` (captures successives), `--act <actions>` (pilote automatique), `--look <droite,haut>`, `--spawn <x,z>`, `--size <largeur,hauteur>`. `--act turn` fait tourner la caméra, `--act nod` la fait monter et descendre. L'écran de l'utilisateur est un 3440×1440 à 144 Hz, soit 6,9 ms par image : vérifier aussi en 21:9.
- Vérifier une sensation sans clavier : `cargo dev -- --scene test --act aim,fire --frames 6,1 --screenshot <fichier>`. Le pilote automatique passe par les vraies entrées et ne capture pas la souris.
- Aller droit à une situation : `cargo dev -- --scene street --phase rampage --spawn 1.2,-46`. Pour essayer des réglages sans toucher au dépôt, pointer `BEVY_ASSET_ROOT` vers un dossier qui contient une copie de `assets/`.
- Écouter la musique en jeu : `cargo dev -- --scene style --cycle 8`.
- `--act confirm` valide les menus, pour enchaîner mort et reprise. Changer `XDG_DATA_HOME` isole la sauvegarde pendant un essai. Avec `--scene`, elle reste en mémoire et ne touche pas à la vraie partie.
- `--bench` : lancer seul et répéter. Une moyenne de 16,67 ms signifie que le compositeur a bridé la cadence, pas que le jeu est lent.
- Raccourcis présents : F1 phase suivante du monstre, F2 palette forcée, F3 panneau du directeur, F4 apparition choisie par le directeur, Maj+F4 faux présage, F12 capture dans `screenshots/`. Caméra libre : WASD, E/Q, souris.
- Raccourcis de debug visés : téléportation, invincibilité, munitions, forcer une phase du monstre, changer de palette, afficher navigation et collisions.
- Pour un changement visuel, produire une capture et la **regarder**.

## 10. Accessibilité et confort

Sous-titres et indications sonores, taille du texte, intensité réglable des secousses et flashs, champ de vision, aide à la visée, maintien ou bascule pour viser et sprinter, palettes alternatives pour daltoniens. Aucun flash rapide répété, même pendant le combat final.

## 11. Risques

| Risque | Réponse |
|---|---|
| Style illisible en mouvement | M1 avant tout contenu, hachures ancrées aux surfaces |
| Monstre géant peu crédible ou caméra confuse | Tester l'échelle dès M1, itérer en M4 |
| Animations disparates | Un seul squelette humanoïde, animations d'une même famille |
| Monstre généré par script trop rudimentaire | Miser sur la silhouette, l'ombre et le cadrage. Sinon, demander un modèle à l'utilisateur |
| Apparition aléatoire injuste | Scénarios préparés par zone, conditions strictes, présage systématique |
| Dépendance en retard ou incompatible WASM | Contrôle en M0, isolation derrière nos propres plugins |
| Explosion du périmètre | Rien au-delà des quatre zones avant la fin de M8 |

## 12. Règles de travail

- Lire ce fichier en entier avant de coder. Avancer **un jalon à la fois** et garder le jeu lançable.
- Code et identifiants en anglais. Textes du jeu **en anglais**, décidé par l'utilisateur le 2026-12-18 (concision, public international), dans `assets/data/en.locale.ron`. Vocabulaire habituel du genre, sans style littéraire : `Open`, `Handgun Ammo`, `Locked`. Une porte verrouillée affiche aussi `Open`, on découvre le verrou en essayant.
- Aucune valeur d'équilibrage en dur : `assets/data/`.
- Pas de `unwrap()` sur des données externes ou des assets. Pas de `unsafe` sans justification écrite.
- Mettre ce fichier à jour quand une décision change, avec la raison.
- Demander à l'utilisateur avant de modifier une décision validée (section 1), d'ajouter un asset payant ou de publier quoi que ce soit.

### Prérequis machine

Présents : Rust 1.99.1, cibles `wasm32-unknown-unknown` et `x86_64-pc-windows-gnu`, `clang`, `lld`, Blender 5.3.1 (export `.glb` sans interface vérifié avec `blender -b`).

### Questions ouvertes

1. **Musique :** synthèse provisoire, décidé avec l'utilisateur le 2026-12-18. Il l'adaptera ou la remplacera plus tard.
2. **Noms** d'Inès, de Valmer et de Ressac : conservés jusqu'à nouvel ordre, l'utilisateur dira s'il veut en changer.
3. **Diffusion :** le dépôt est public, donc aucun asset dont la licence interdit de redistribuer les fichiers bruts.
