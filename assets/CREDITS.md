# Crédits des assets

| Fichier | Source | Auteur | Licence | Modifications |
|---|---|---|---|---|
| `models/ines.glb` (corps, cheveux) | [Universal Base Characters, Standard](https://quaternius.com/packs/universalbasecharacters.html) | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Vêtements, bottes, ceinture et étui ajoutés, maillage lissé, textures retirées, os des armes ajoutés |
| `models/ines.glb` (animations) | [Universal Animation Library, Standard](https://quaternius.com/packs/universalanimationlibrary.html) | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Reportées sur le squelette ci-dessus et renommées. Les poses au fusil et les changements d'arme sont créés par `tools/blender/ines.py` |
| `models/drowned.glb`, `models/crawler.glb` (corps, cheveux) | [Universal Base Characters, Standard](https://quaternius.com/packs/universalbasecharacters.html) | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Corps et visages resculptés, vêtements, algues, coquillages, nageoires et griffes ajoutés, textures retirées |
| `models/drowned.glb`, `models/crawler.glb` (animations) | [Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html) et [Universal Animation Library 2](https://quaternius.itch.io/universal-animation-library-2), Standard | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Reportées sur les corps ci-dessus et modifiées. La reptation et le Rampant sont animés par `tools/blender/creatures.py` |
| `audio/pistol_indoor_*.ogg` | [The Free Firearm Sound Library](https://opengameart.org/content/the-free-firearm-sound-library) (Walther PPQ, 1911) | Ben Jaszczak, Brian Nelson, Kevin Heras, Matthew Nanney | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Découpe, mélange, grave relevé, saturation légère, par `tools/audio/gunshot.py` |
| `audio/pistol_indoor_*.ogg` (acoustique) | [Small pistol gunshot indoors](https://freesound.org/s/402789/), aperçu MP3 | acidsnowflake | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Mélangé aux prises ci-dessus, par `tools/audio/gunshot.py` |
| `audio/pistol_reload.ogg` | [Handgun Reload Sound Effect](https://opengameart.org/content/handgun-reload-sound-effect) | zer0_sol | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Calage, corps relevé, saturation légère, par `tools/audio/handling.py` |
| `audio/pistol_dry.ogg` | [Pistol Dry Fire (Bersa BP9CC 9x19)](https://freesound.org/s/467183/), aperçu MP3 | Sophia O. Caldwell (Sophia_C), https://industrialgradenerd.com | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), **crédit obligatoire au générique** | Calage, corps relevé, saturation légère, par `tools/audio/handling.py` |
| `audio/shotgun_1.ogg`, `audio/shotgun_2.ogg`, `audio/shotgun_reload.ogg` | Dérivés des enregistrements de pistolet ci-dessus | Mêmes auteurs | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Ralentis, superposés et alourdis par `tools/audio/survival.py` |
| `fonts/noto_sans_medium.ttf` | [Noto Sans Medium 2.015](https://github.com/notofonts/latin-greek-cyrillic) | The Noto Project Authors | [SIL OFL 1.1](https://scripts.sil.org/OFL), texte dans `fonts/OFL.txt` | Réduite aux caractères latins |

Licences vérifiées le 2026-12-18, et le 2026-12-19 pour Universal Animation Library 2, sur les pages des packs et dans les fichiers de licence des archives.

## Créations du projet

| Fichier | Généré par |
|---|---|
| `models/pistol.glb`, `models/shotgun.glb` | `tools/blender/guns.py` |
| `data/*.anatomy.ron` | `tools/blender/creatures.py` |
| `audio/*.ogg`, sauf `pistol_*` et `shotgun_*` | `tools/audio/sfx.py` et `tools/audio/survival.py`, par synthèse, sans échantillon externe |
| Hachures et ciel | code de `game_client/src/render` |

## Régénérer les modèles

Télécharger et décompresser les trois packs « Standard » (gratuits), puis :

```
blender -b -P tools/blender/ines.py -- "<Universal Base Characters[Standard]>" "<Animation Library[Standard]>" assets/models/ines.glb
blender -b -P tools/blender/creatures.py -- "<Universal Base Characters[Standard]>" "<Animation Library[Standard]>" "<Animation Library 2[Standard]>" assets
blender -b -P tools/blender/guns.py -- assets/models
```
