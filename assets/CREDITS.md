# Crédits des assets

| Fichier | Source | Auteur | Licence | Modifications |
|---|---|---|---|---|
| `models/ines.glb` (corps, cheveux) | [Universal Base Characters, Standard](https://quaternius.com/packs/universalbasecharacters.html) | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Vêtements, bottes, ceinture et étui ajoutés, maillage lissé, textures retirées, os de l'arme ajouté |
| `models/ines.glb` (animations) | [Universal Animation Library, Standard](https://quaternius.com/packs/universalanimationlibrary.html) | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | 13 animations reportées sur le squelette ci-dessus et renommées |
| `audio/pistol_indoor_*.ogg`, `audio/pistol_outdoor_*.ogg` | [The Free Firearm Sound Library](https://opengameart.org/content/the-free-firearm-sound-library) (Walther PPQ, 1911) | Ben Jaszczak, Brian Nelson, Kevin Heras, Matthew Nanney | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Découpe, mélange, grave relevé, saturation légère, par `tools/audio/gunshot.py` |
| `audio/pistol_indoor_*.ogg` (acoustique) | [Small pistol gunshot indoors](https://freesound.org/s/402789/), aperçu MP3 | acidsnowflake | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Mélangé aux prises ci-dessus, par `tools/audio/gunshot.py` |
| `audio/pistol_reload.ogg` | [Handgun Reload Sound Effect](https://opengameart.org/content/handgun-reload-sound-effect) | zer0_sol | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Calage, corps relevé, saturation légère, par `tools/audio/handling.py` |
| `audio/pistol_dry.ogg` | [Pistol Dry Fire (Bersa BP9CC 9x19)](https://freesound.org/s/467183/), aperçu MP3 | Sophia O. Caldwell (Sophia_C), https://industrialgradenerd.com | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), **crédit obligatoire au générique** | Calage, corps relevé, saturation légère, par `tools/audio/handling.py` |
| `audio/shotgun_1.ogg`, `audio/shotgun_2.ogg`, `audio/shotgun_reload.ogg` | Dérivés des enregistrements de pistolet ci-dessus | Mêmes auteurs | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Ralentis, superposés et alourdis par `tools/audio/survival.py` |
| `fonts/noto_sans_medium.ttf` | [Noto Sans Medium 2.015](https://github.com/notofonts/latin-greek-cyrillic) | The Noto Project Authors | [SIL OFL 1.1](https://scripts.sil.org/OFL), texte dans `fonts/OFL.txt` | Réduite aux caractères latins |

Licences vérifiées le 2026-12-18 sur les pages des packs et dans les fichiers de licence des archives.

## Créations du projet

| Fichier | Généré par |
|---|---|
| `models/pistol.glb` | `tools/blender/pistol.py` |
| `audio/*.ogg`, sauf `pistol_*` et `shotgun_*` | `tools/audio/sfx.py`, `tools/audio/survival.py`, `tools/audio/monster.py` et `tools/audio/music.py` (`music_*`), par synthèse, sans échantillon externe |
| Hachures et ciel | code de `game_client/src/render` |

## Régénérer Inès

Télécharger et décompresser les deux packs « Standard » (gratuits), puis :

```
blender -b -P tools/blender/ines.py -- "<Universal Base Characters[Standard]>" "<Animation Library[Standard]>" assets/models/ines.glb
```
