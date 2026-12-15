# Tobin IA Vidéo Studio

Application de bureau (macOS, Windows, Linux) qui fabrique **une vidéo animée 2D** à partir d'un sujet en français :

1. **Claude Opus** écrit le scénario et le storyboard (JSON validé par `schemas/storyboard.schema.json`) ;
2. vous **relisez et modifiez** le storyboard : narration, décors, poses, accessoires, et le « réalisateur » (Claude) pour retoucher une scène ;
3. **ElevenLabs** lit la narration avec une **voix existante** de votre compte ; l'horodatage cale les lèvres et les sous-titres ;
4. le moteur Rust dessine chaque image (personnage Tobin IA, décors, logo en filigrane) puis **FFmpeg** produit un **MP4 H.264/AAC** (9:16 ou 16:9) et un **.srt**.

L'application **ne publie rien** : pas de compte social, pas d'OAuth, pas de planification. Vous publiez vous-même le MP4.

## Installer l'application (Mac et Windows, sans rien d'autre)

Les deux versions sont natives et incluent FFmpeg : rien d'autre à installer. Elles ne sont pas signées.

**Windows 10/11** : décompressez `Tobin-IA-Video-Studio-<version>-Windows.zip` puis double-cliquez sur `Tobin IA Video Studio.exe`. Si Windows affiche « Windows a protégé votre ordinateur », cliquez sur « Informations complémentaires » puis sur « Exécuter quand même ». Gardez le dossier `ffmpeg` à côté de l'exécutable.

**Télécharger** : https://github.com/xkz3456vx-eng/Tobin-IA/actions → dernier run « CI » réussi (coche verte) → en bas, section *Artifacts* : `tobin-studio-macOS-dmg` ou `tobin-studio-Windows-zip`. Il faut être connecté à GitHub. Le fichier arrive dans un zip : double-cliquez dessus pour obtenir le `.dmg` ou le zip Windows.

**macOS 11 ou plus (Apple Silicon et Intel)** : ouvrez `Tobin-IA-Video-Studio-<version>-macOS.dmg` et glissez l'app dans Applications. Au premier lancement, macOS bloque l'app non signée :
- macOS 15 et plus : Réglages Système → Confidentialité et sécurité → « Ouvrir quand même » ;
- versions précédentes : clic droit sur l'app → Ouvrir ;
- ou bien, dans le Terminal : `xattr -cr "/Applications/Tobin IA Video Studio.app"`.

### Fabriquer les paquets

- **.dmg** : sur n'importe quel Mac avec Rust (https://rustup.rs) et les outils de ligne de commande Xcode (`xcode-select --install`), lancez `./packaging/macos/build-dmg.sh`. Le script compile l'app universelle, ajoute FFmpeg 9.1 (empreintes SHA-256 vérifiées), crée l'icône, signe l'app en mode ad hoc (sans compte Apple), lance la démo pour contrôle et produit `dist/*.dmg`.
- **.zip Windows** : `./packaging/windows/build-zip.sh`, sous Windows (Git Bash) ou sous Linux (compilation croisée, `mingw-w64` et `zip` requis).
- **CI** : le workflow GitHub Actions produit les deux paquets, à condition qu'Actions soit activé sur le dépôt.

## Installation

Prérequis communs : Rust stable (https://rustup.rs, `rustup default stable`) et **FFmpeg + FFprobe** dans le `PATH`.

| Système | FFmpeg | Autres prérequis |
|---|---|---|
| macOS | `brew install ffmpeg` | `xcode-select --install` |
| Windows 10/11 | `winget install Gyan.FFmpeg` (ou `choco install ffmpeg`), puis rouvrir le terminal | Build Tools for Visual Studio, charge « Développement Desktop en C++ » |
| Debian / Ubuntu | `sudo apt install ffmpeg` | compilation : `sudo apt install build-essential pkg-config libdbus-1-dev` ; exécution : `libxkbcommon-x11-0` (X11) et un service Secret Service (GNOME Keyring, KeePassXC…) pour le trousseau |
| Fedora | `sudo dnf install ffmpeg-free` (ou `ffmpeg` via RPM Fusion) | `sudo dnf install dbus-devel pkgconf` |
| Arch | `sudo pacman -S ffmpeg` | `sudo pacman -S dbus` |

Vérifier : `ffmpeg -version` et `ffprobe -version`. Si FFmpeg est installé ailleurs, indiquez son chemin dans **Réglages → Vidéo et chemins**.

```bash
cargo build --release
```

La CI (`.github/workflows/ci.yml`) compile, teste et produit une archive par système (*Actions* → *Artifacts* `tobin-studio-Linux`, `-macOS`, `-Windows`), une fois GitHub Actions activé sur le dépôt. Le binaire embarque polices, logo, rig, schéma et prompt : seul FFmpeg doit être installé à part. Sur macOS, le binaire n'est pas signé : après extraction, `xattr -d com.apple.quarantine tobin-studio` (ou clic droit → Ouvrir).

## Lancer

```bash
cargo run --release -p studio-app              # interface
./target/release/tobin-studio demo             # démo hors ligne → out/demo_9x16.mp4 (gratuite)
./target/release/tobin-studio demo --format 16:9 --out out/demo_16x9.mp4
```

### Interface

- **1 Sujet** : votre sujet, des documents texte facultatifs (glisser-déposer), le format et la durée. « Générer le storyboard » appelle Claude Opus. « Charger la démo hors ligne » ne coûte rien.
- **2 Storyboard** : vignettes des scènes, modification de chaque scène (panneau de droite), réordonner, dupliquer, supprimer. « Demander au réalisateur » renvoie **une seule scène** à Claude. Une modification peut être annulée.
- **3 Génération** : étapes, image en cours, journal, annulation (aucun fichier partiel). « Reprendre » repart du cache : les voix déjà générées ne sont jamais redemandées.
- **4 Aperçu et export** : image du MP4 à n'importe quel instant, ouverture dans le lecteur du système, couverture PNG, chemin du `.srt`, consommation (jetons Claude, caractères ElevenLabs).
- **Réglages** : clés, modèle Opus, voix ElevenLabs (liste de vos voix), prononciations, chemins FFmpeg, sous-titres incrustés.

### Ligne de commande

```bash
tobin-studio generate --sujet "Pourquoi l'humain valide chaque action de l'IA" --format 9:16 --duree 45
tobin-studio generate --sujet "…" --document notes.md --storyboard-seul   # Claude seulement, pas de voix ni de rendu
tobin-studio render out/mon-storyboard.storyboard.json --format 16:9
tobin-studio render storyboard.json --voix-test                           # sans ElevenLabs
tobin-studio validate storyboard.json
tobin-studio voix                                                          # liste vos voix ElevenLabs
tobin-studio planche --out out/personnage.png                              # toutes les poses et expressions
```

`generate` et `render` sans `--voix-test` font des **appels payants** (Claude, ElevenLabs).

## Personnaliser pour une autre entreprise (marque blanche)

**Réglages → Marque et entreprise** (ou la section `[brand]` de `config.toml`) :

| Réglage | Effet |
|---|---|
| Nom de l'entreprise | barre latérale |
| Nom du logiciel | titre de la fenêtre |
| Texte sur la tenue | inscription sur la tenue du personnage (la taille s'adapte aux noms longs) |
| Logo (SVG) | filigrane et badge de chaque image, insigne sur la tenue, icône de la fenêtre ; glisser un fichier `.svg` sur la fenêtre Réglages suffit |
| Faits autorisés pour l'IA | seuls faits que l'IA peut affirmer sur l'entreprise |
| Prompt système | consignes envoyées à chaque appel (Claude API, Claude Code ou Codex) |
| Couleur principale et d'accent | thème de l'interface, pastilles de texte, accessoires, décors et mot en cours des sous-titres |
| Tenue (veste, bandes, pantalon, chaussures) | couleurs de la tenue du personnage |

Un texte vide reprend la version d'origine. Le prompt système d'origine nomme Tobin IA et OCC MIND : pour une autre entreprise, cliquez sur « Personnaliser » et adaptez-le. Le visage du personnage reste le même ; « Rétablir les couleurs Tobin IA » revient à la charte d'origine. Les couleurs sont refusées si elles ne sont pas au format `#RRGGBB`.

### Créer son propre personnage ou sa mascotte

**Réglages → Personnage ou mascotte** :

1. « Copier le prompt pour ChatGPT ou Gemini », puis collez-le dans l'une de ces IA (le texte est aussi dans `prompts/personnage.md`).
2. L'IA pose ses questions une par une : entreprise, personnalité, peau, coiffure, barbe, lunettes, couleurs de la tenue, texte sur la tenue. Elle résume la mascotte et vous demande de valider.
3. Elle renvoie une fiche JSON : collez-la dans le champ prévu, puis « Appliquer la fiche ». L'aperçu montre toutes les poses et expressions ; « Enregistrer les réglages » la conserve.

La fiche est vérifiée avant usage : options connues seulement (coiffure `none`/`short`/`long`, barbe `none`/`moustache`/`short`), couleurs `#RRGGBB`, texte de 24 caractères au plus. Le personnage reste un dessin animé par le logiciel (poses, expressions, synchronisation des lèvres) : aucune image n'est générée par l'application. « Rétablir le personnage Tobin IA » revient au personnage d'origine.

## Connexion à l'IA : clé API, Claude Code ou Codex

Trois possibilités, au choix dans **Réglages → Connexion à l'IA** (ou `claude.connection` dans `config.toml`) :

- **Clé API Anthropic** (`connection = "api"`) : facturation à l'usage sur la console Anthropic.
- **Claude Code** (`connection = "claude_code"`) : l'application lance la commande `claude -p` et utilise **la connexion de Claude Code**, par exemple votre abonnement Claude, sans clé API. Installez Claude Code, lancez `claude` une fois dans un terminal pour vous connecter, puis choisissez cette option. L'application transmet le même prompt système (`--system-prompt-file`), le même modèle Opus (`--model`), désactive tous les outils (`--tools ""`) et envoie le sujet sur l'entrée standard. Si la commande n'est pas trouvée automatiquement, indiquez son chemin (bouton « Détecter »).

- **Codex** (`connection = "codex"`) : l'application lance `codex exec` et utilise la connexion de Codex (par exemple un abonnement ChatGPT). Le prompt système est passé comme instructions du modèle (`model_instructions_file`), le sujet sur l'entrée standard, dans un dossier vide et un bac à sable en lecture seule. Modèle : `codex_model` (vide = celui de Codex). Lancez `codex login` une fois avant.

Dans tous les cas : mêmes validations du JSON, mêmes corrections (deux au plus), aucun repli vers un autre modèle. La CLI suit le même réglage : `tobin-studio generate …` utilise la connexion choisie.

## Clés API

Jamais dans le code ni dans `config.toml`. Deux possibilités :

- **Réglages → Clés API → Enregistrer dans le trousseau** (Trousseau macOS, Gestionnaire d'identification Windows, Secret Service Linux) ;
- ou les variables d'environnement `ANTHROPIC_API_KEY` et `ELEVENLABS_API_KEY`, qui ont priorité.

La clé Anthropic est une clé de l'API Claude (console Anthropic), distincte d'un abonnement claude.ai.

## Configuration

`config.toml` est créé au premier lancement ; son chemin exact est affiché dans **Réglages** (Linux : `~/.config/tobiniavideostudio/config.toml`). Modèle commenté : `config.example.toml`. Points clés :

- `claude.model = "claude-opus-5-5"` : **Opus uniquement**. L'application n'utilise jamais un autre modèle en douce : pas de repli serveur (`fallbacks`), un refus de Claude est affiché tel quel.
- `elevenlabs.voice_id` : identifiant d'une voix **existante et autorisée** sur votre compte. L'application ne crée, ne clone ni ne modifie aucune voix.
- `[pronunciations]` : par exemple `"n8n" = "n huit n"`.

## Comment Claude est appelé

- Le champ `system` contient **exactement** `prompts/systeme-video.md`, à chaque appel (écriture ou modification de scène).
- Le catalogue autorisé, les faits de marque (`tobin_facts.md`), le schéma JSON et les consignes techniques sont dans le message utilisateur, **séparés** du sujet et des documents, eux-mêmes placés dans des balises `<sujet>`, `<document>` et `<demande>` et présentés comme des données.
- Réponse JSON validée (schéma + règles Rust). Si elle est invalide, Claude reçoit la liste des erreurs, **deux fois au plus**. Ensuite, l'erreur est affichée et la réponse brute est enregistrée dans `projects/<id>/debug/`.

## Personnage et logo

- Rig : `assets/character/rig_base.svg` (référence fournie, inchangée). Le moteur reprend ses formes et couleurs, découpées en pièces articulées : 11 poses, 8 expressions, 5 bouches pour la synchro labiale, clignements, respiration.
- Logo : `assets/brand/logo-tobin-ia.svg` (inchangé), en filigrane sur chaque image et en badge dans le coin.
- Aucun générateur d'images ni de vidéos : tout est dessiné en SVG puis rendu par `resvg`.

## Tests

```bash
cargo test --workspace --release
```

Ils couvrent la validation (12 JSON invalides refusés), le prompt système transmis à l'identique, les réparations et le refus de Claude (serveur simulé), ElevenLabs (décodage, 401/402/429, cache sans nouvel appel), les sous-titres, les visèmes, l'identité du personnage dans chaque pose, la présence du logo, le rendu déterministe, la démo MP4 9:16 et 16:9 contrôlée par FFprobe et l'annulation propre. Aucun test n'appelle les API réelles.

## Dépannage

| Symptôme | Solution |
|---|---|
| « FFmpeg introuvable » | Installer FFmpeg (tableau ci-dessus) ou renseigner son chemin dans Réglages. |
| « Trousseau du système » sous Linux | Démarrer GNOME Keyring ou KeePassXC (Secret Service), ou utiliser les variables d'environnement. |
| « Crédits ElevenLabs insuffisants » | Recharger le compte puis « Reprendre » : les scènes déjà générées viennent du cache. |
| « Claude a refusé cette demande » | Reformuler le sujet. Aucun autre modèle n'est essayé. |
| « Claude n'a pas produit un JSON valide » | Relancer ; la réponse brute est dans `projects/<id>/debug/`. |
| Modèle introuvable (404) | Mettre à jour `claude.model` (identifiant Opus actuel). |

## Ce que l'application ne fait pas

Publication ou planification sur les réseaux, création de comptes, création ou clonage de voix, génération d'images ou de vidéos par un modèle, avatar photoréaliste, musique.

## Points ouverts

- Prononciation de « Tobin IA » et réglages de voix (`voice_settings` par style) à valider à l'écoute avec la voix choisie.
- `elevenlabs.voice_id` à renseigner.
- Identifiant du modèle Opus à confirmer au moment de l'utilisation (`claude-opus-5-5` par défaut).
- Le parcours complet avec les vraies API n'a pas encore été lancé (aucun appel payant pendant le développement).
- La CI n'a pas encore tourné : GitHub refuse de démarrer tout workflow sur ce dépôt privé (`startup_failure`, même pour un workflow d'une ligne). À vérifier dans Settings → Actions et dans la facturation du compte.
- macOS et Windows : compilation, trousseau, détection de FFmpeg et ouverture des fichiers restent à vérifier sur une vraie machine ou par la CI.

## Passation

- Code : `crates/studio-core` (modèle, validation, Claude, ElevenLabs, cache), `crates/studio-render` (rig, scènes, FFmpeg), `crates/studio-app` (interface et CLI).
- À modifier sans toucher au code : `prompts/systeme-video.md`, `tobin_facts.md`, `config.toml`.
- Démo hors ligne : `examples/demo/` (narration de test régénérable avec `examples/demo/make_fixtures.sh`, qui nécessite espeak-ng).
