<p align="center">
  <img src="assets/AppIcon.png" width="128" height="128" alt="Icône de Diktation">
</p>

<h1 align="center">Diktation</h1>

<p align="center">
  <b>Parlez naturellement, Diktation écrit.</b><br>
  Dictée vocale privée et hors ligne pour macOS. Maintenez une touche, parlez, relâchez : le texte apparaît là où est votre curseur.
</p>

<p align="center">
  <a href="https://github.com/Senooy/Diktation/releases/latest"><b>Télécharger pour Mac</b></a> ·
  <a href="README.md">Read in English</a>
</p>

<p align="center">
  <img src="assets/screenshots/welcome-fr.png" width="746" alt="Accueil de Diktation">
</p>

---

Diktation est une alternative libre et gratuite aux apps de dictée par abonnement. La reconnaissance vocale tourne **entièrement sur votre Mac** avec **Cohere Transcribe 2** sur le GPU Apple Silicon via **MLX FP16** (Metal). Pas de compte, pas de cloud, pas d'abonnement, pas de télémétrie. Votre voix et vos textes ne quittent jamais la machine.

## Fonctions

- **Maintenir pour dicter, partout.** Maintenez <kbd>fn</kbd> dans n'importe quelle app, parlez, relâchez : le texte est collé au curseur. Une phrase revient en bien moins d'une seconde sur puce Apple.
- **Mains libres.** Deux appuis rapides sur <kbd>fn</kbd> pour écouter sans tenir la touche ; un nouvel appui termine. <kbd>esc</kbd> annule.
- **Texte propre.** Ponctuation et majuscules par le modèle, hésitations (« euh », « heu ») retirées, commandes vocales « à la ligne » et « nouveau paragraphe ».
- **Style selon l'app** *(Apple Intelligence, sur le Mac)*. Emails soignés, messagerie pro neutre, messages perso décontractés. Un ton par catégorie, ou la dictée brute.
- **Mode commande** *(Apple Intelligence, sur le Mac)*. Sélectionnez du texte, maintenez <kbd>fn</kbd> + <kbd>⌃</kbd> et dites quoi en faire : « rends ça plus poli », « traduis en anglais », « fais-en une liste ». Sans sélection, Diktation rédige ce que vous demandez.
- **Dictionnaire personnel.** Noms propres, marques et jargon sont soufflés au modèle avant chaque dictée, plus des corrections automatiques pour les mots qu'il écorche toujours.
- **Raccourcis vocaux.** Dites « mon adresse mail » et Diktation la tape. Pareil pour une signature, un lien, une réponse type.
- **Mode réunion.** Un espace dédié avec enregistrement en présentiel (micro) ou en visio (micro + son du Mac), transcription progressive, intervenants identifiés à la fin et notes personnelles côte à côte. Renommez les intervenants et exportez transcription + notes en Markdown. [Utilisation et limites](docs/mode-reunion.md).
- **Intervenants et horodatages.** Analyse locale à la demande depuis l’historique et l'espace Réunions : détection des voix, nombre automatique ou imposé, décodage GPU par lots de tous les tours de parole, copie du texte par intervenant. Deux modèles supplémentaires (~47 Mo), disponibles dans les réglages. Les numéros sont propres à chaque enregistrement.
- **Historique.** Chaque dictée reste sur le Mac, avec recherche et audio pour re-transcrire. Suppression automatique après 24 h en option. <kbd>⌃</kbd><kbd>⌘</kbd><kbd>V</kbd> recolle la dernière.
- **Une petite pastille flottante** montre l'app où vous dictez et la forme d'onde en direct, puis s'efface.
- **Interface en français ou en anglais**, selon la langue du Mac. La dictée fonctionne dans de nombreuses langues (français, anglais, espagnol, allemand, italien, arabe, détection auto…).

## Configuration requise

- Un Mac à **puce Apple** (M1 ou plus récent).
- **macOS 14 Sonoma** ou plus récent. Le style selon l'app et le mode commande demandent **macOS 26** avec Apple Intelligence activé ; tout le reste fonctionne sans.
- Environ **1 Go** d'espace libre pour le modèle recommandé **Cohere Transcribe 2 Nano** (~4,3 Go pour **Cohere Transcribe 2**).

## Installation

1. Téléchargez `Diktation-<version>.dmg` depuis la [dernière version](https://github.com/Senooy/Diktation/releases/latest).
2. Ouvrez-le et glissez **Diktation** dans **Applications**. L'app est signée et notarisée par Apple.
3. Lancez-la. L'accueil vous guide pas à pas :
   - téléchargement du modèle de transcription (avec progression, reprise possible),
   - autorisation du **micro**,
   - autorisation **Accessibilité** (raccourci global et collage dans les autres apps),
   - vérification du raccourci, puis première dictée.

> **Astuce :** si l'appui sur <kbd>fn</kbd> ouvre aussi les emojis ou la dictée d'Apple, réglez **Réglages Système → Clavier → « Touche 🌐 » → « Ne rien faire »**, ou choisissez un autre raccourci dans les réglages de Diktation (toute combinaison de modificateurs, par exemple <kbd>⌥</kbd> droite).

## Utilisation

| Geste | Effet |
|---|---|
| Maintenir <kbd>fn</kbd> | Écoute ; relâcher pour transcrire et coller |
| Deux appuis sur <kbd>fn</kbd> | Mains libres ; un appui pour terminer |
| <kbd>esc</kbd> pendant l'écoute | Annuler |
| Maintenir <kbd>fn</kbd> + <kbd>⌃</kbd> | Mode commande sur le texte sélectionné |
| <kbd>⌃</kbd> <kbd>⌘</kbd> <kbd>V</kbd> | Recoller la dernière dictée |
| Dire « à la ligne » / « nouveau paragraphe » | Saut de ligne ou de paragraphe |

L'icône de la barre des menus donne accès à la fenêtre, à la dernière dictée et à Quitter. Fermer la fenêtre range Diktation dans la barre des menus : l'app quitte le Dock et le raccourci reste actif. On la rouvre depuis l'icône de la barre des menus ou en relançant l'app.

## Confidentialité

- Le micro reste actif pendant la dictée puis jusqu’à 10 secondes pour faciliter l’enchaînement. Une pré-écoute de 300 ms est gardée en mémoire pendant cette période ; le flux repasse ensuite en pause.
- La transcription tourne en local avec **Cohere Transcribe 2** sur MLX (GPU Apple Silicon). Le style et le mode commande utilisent le modèle d'Apple sur l'appareil (framework FoundationModels).
- Le réseau sert aux vérifications et téléchargements des mises à jour via GitHub Releases ainsi qu’au téléchargement vérifié (SHA-256) des modèles : [CohereLabs sur Hugging Face](https://huggingface.co/CohereLabs) et modèles de diarisation [sherpa-onnx sur GitHub](https://github.com/k2-fsa/sherpa-onnx/releases). La transcription et l’analyse des intervenants restent locales.
- Historique, audio et réglages sont dans `~/Library/Application Support/Diktation`. Supprimez ce dossier pour tout effacer.

## Modèles

On choisit et télécharge les modèles dans **Réglages → Modèle de transcription** (ou à l'accueil). Diktation se concentre exclusivement sur **Cohere Transcribe 2** accéléré en FP16 sur le GPU Apple Silicon via MLX (noyaux Metal fusionnés, cache KV pré-alloué, VAD adaptatif et décodage GPU par lots). Temps mesurés sur M5 Pro, modèle chargé.

| Modèle | Téléchargement | RAM | Langues | Dictée 7 s | Réunion 4m17s | Remarques |
|---|---|---|---|---|---|---|
| **Cohere Transcribe 2 Nano** | 914 Mo | ~1 Go | 14 + auto | **55 ms** (129× TR) | **1,23 s** (208× TR) | Recommandé ; instantané et précis |
| **Cohere Transcribe 2** | 4,3 Go | ~4,5 Go | 14 + auto | **153 ms** (46× TR) | **3,30 s** (78× TR) | Précision maximale |

Langues prises en charge : français, anglais, allemand, espagnol, italien, portugais, néerlandais, polonais, grec, arabe, japonais, chinois, coréen, vietnamien, plus détection automatique. Chaque modèle garde sa propre licence (voir sa page sur Hugging Face). Les modèles sont rangés dans `~/Library/Application Support/Diktation/models` et vérifiés par empreinte SHA-256.

Les nouveaux réglages, les limites de l’analyse des intervenants et les mesures de latence sont détaillés dans [la note de validation](docs/transcription-et-intervenants.md).

## Compiler soi-même

Il faut les outils en ligne de commande de Xcode, Rust (via [rustup](https://rustup.rs)) et CMake.

```sh
git clone https://github.com/Senooy/Diktation.git
cd Diktation
./bundle.sh          # compile le cœur Rust et l'app SwiftUI, puis signe Diktation.app
open Diktation.app
```

À partir de 1.2.0, les mises à jour sont vérifiées automatiquement et téléchargées en arrière-plan via Sparkle. Les options sont dans Réglages → Mises à jour. Les versions antérieures nécessitent une dernière installation manuelle. Voir le [guide de distribution](docs/mises-a-jour.md) pour la signature, la notarisation et GitHub Actions.

`./release.sh` produit un DMG notarisé (certificat Developer ID et profil `notarytool` requis, voir l'en-tête du script). L'architecture est décrite dans le [README anglais](README.md#how-it-works).

## Licence

[MIT](LICENSE) © 2026 Younes Khelifi
