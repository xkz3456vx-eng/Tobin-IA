# Tobin IA Vidéo Studio

Le studio propose deux modes de création sur macOS, Windows et Linux.

- **Animation 2D** transforme un sujet en français en scènes modifiables. Claude Opus prépare le scénario. Après relecture, le moteur Rust dessine le personnage, les décors et le logo. FFmpeg crée le MP4 H.264/AAC et les sous-titres SRT.
- **Vidéo réaliste** crée un plan à partir de votre description, avec le moteur de votre choix :
  - **Wan 2.2** sur votre ordinateur via ComfyUI, gratuit ;
  - **Google Gemini Omni Flash**, le remplaçant officiel de Veo dans l’API Gemini, payant ;
  - **Grok Imagine**, payant ;
  - un **MP4 importé**, créé par exemple dans Flow avec Veo.

  Le studio y ajoute la voix et les sous-titres. Seule la description est envoyée, et le coût est affiché puis doit être accepté avant toute génération payante.

Vous pouvez utiliser une voix existante avec ElevenLabs ou un serveur vocal local compatible, ou garder une vidéo silencieuse.

L'application **ne publie rien** et ne planifie rien : vous publiez vous-même le MP4. Seules exceptions : les connexions facultatives à YouTube, Instagram, Facebook, TikTok et X, en **lecture seule**, pour afficher vos statistiques.

## Installer l'application (Mac et Windows, sans rien d'autre)

Les deux versions natives incluent FFmpeg. Les services de voix et ComfyUI sont facultatifs et restent à configurer séparément.

**Windows 10/11** : décompressez `Tobin-IA-Video-Studio-<version>-Windows.zip` puis double-cliquez sur `Tobin IA Video Studio.exe`. Si Windows affiche « Windows a protégé votre ordinateur », cliquez sur « Informations complémentaires » puis sur « Exécuter quand même ». Gardez le dossier `ffmpeg` à côté de l'exécutable.

**Télécharger** : https://github.com/xkz3456vx-eng/Tobin-IA/actions → dernier run « CI » réussi (coche verte) → en bas, section *Artifacts* : `tobin-studio-macOS-dmg` ou `tobin-studio-Windows-zip`. Il faut être connecté à GitHub. Le fichier arrive dans un zip : double-cliquez dessus pour obtenir le `.dmg` ou le zip Windows.

### Installer sur Mac

Le disque universel contient le studio, FFmpeg, FFprobe et un guide en français. Prévoyez macOS 12 ou plus récent sur Apple Silicon, macOS 11 ou plus récent sur Intel.

1. Ouvrez `Tobin-IA-Video-Studio-<version>-macOS.dmg`.
2. Faites glisser **Tobin IA Video Studio** sur **Applications**. Au clavier, copiez l’application avec ⌘ C, ouvrez Applications avec ⇧ ⌘ A puis collez avec ⌘ V.
3. Éjectez le disque, ouvrez le studio depuis Applications et choisissez **Essayer la démo**. Cliquez sur **Créer la vidéo hors ligne**.

La signature locale ne certifie pas l’identité de l’éditeur. Cette version de test n’est pas notariée par Apple. Si macOS bloque l’ouverture, contrôlez d’abord la provenance du fichier. Le guide **Installation.html** du disque détaille les étapes. En cas d’alerte de logiciel malveillant ou de fichier endommagé, arrêtez l’installation.

Pour comparer le disque à l’empreinte fournie, placez les fichiers `.dmg` et `.dmg.sha256` dans le même dossier puis lancez `shasum -a 256 -c Tobin-IA-Video-Studio-0.1.0-macOS.dmg.sha256` dans ce dossier.

### Fabriquer les paquets

- **.dmg** sur Mac avec Rust et les outils de ligne de commande Xcode, lancez `./packaging/macos/build-dmg.sh`. Le script compile les deux architectures, ajoute FFmpeg, signe localement l’application, lance la démo puis monte le disque en lecture seule pour contrôler son contenu. Le disque et son empreinte sont dans `dist/`. Le module Python facultatif `ds-store==1.3.4` positionne les icônes dans le Finder.
- **.zip macOS depuis Linux** : `SDKROOT=<SDK macOS> ./packaging/macos/build-app-linux.sh`. Il produit l’app universelle signée en ad hoc, avec FFmpeg et le guide d’installation, dans `dist/Tobin-IA-Video-Studio-<version>-macOS.zip`. Outils nécessaires : `cargo-zigbuild` (avec `pip install ziglang`), `rcodesign`, `llvm-lipo`, `png2icns` (icnsutils), ImageMagick et zip. La licence du SDK Apple le réserve au matériel Apple : `build-dmg.sh` sur un Mac reste la voie à privilégier.
- La source par défaut reste FFmpeg 9.1 de Martin Riedl. Pour utiliser la distribution choisie lors de la compilation croisée de test, lancez `TOBIN_FFMPEG_SOURCE=ffmpeg-static ./packaging/macos/build-dmg.sh`. Cette option utilise le lot `b6.1.1` de `eugeneware/ffmpeg-static`. Les deux modes vérifient les empreintes SHA-256 et s’arrêtent en cas d’erreur.
- **.zip Windows** : `./packaging/windows/build-zip.sh`, sous Windows (Git Bash) ou sous Linux (compilation croisée, `mingw-w64` et `zip` requis).
- **CI** : le workflow GitHub Actions produit les deux paquets, à condition qu'Actions soit activé sur le dépôt.

## Installation

Prérequis communs : Rust stable (https://rustup.rs, `rustup default stable`) et **FFmpeg + FFprobe** dans le `PATH`.

| Système | FFmpeg | Autres prérequis |
|---|---|---|
| macOS | `brew install ffmpeg` | `xcode-select --install` |
| Windows 10/11 | `winget install Gyan.FFmpeg` (ou `choco install ffmpeg`), puis rouvrir le terminal | Build Tools for Visual Studio, charge « Développement Desktop en C++ » |
| Debian / Ubuntu | `sudo apt install ffmpeg` | compilation : `sudo apt install build-essential pkg-config libdbus-1-dev libasound2-dev` ; exécution : `libxkbcommon-x11-0` (X11) et un service Secret Service (GNOME Keyring, KeePassXC…) pour le trousseau |
| Fedora | `sudo dnf install ffmpeg-free` (ou `ffmpeg` via RPM Fusion) | `sudo dnf install dbus-devel pkgconf` |
| Arch | `sudo pacman -S ffmpeg` | `sudo pacman -S dbus` |

Vérifier : `ffmpeg -version` et `ffprobe -version`. Si FFmpeg est installé ailleurs, indiquez son chemin dans **Réglages → Vidéo et dossiers**.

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

### Prendre en main le studio

- **Essayer la démo** ouvre un exemple avec trois scènes et des enregistrements fournis. Cliquez sur **Créer la vidéo hors ligne**. Aucun compte n’est nécessaire. Les textes modifiés restent silencieux hors ligne.
- **Créer ma vidéo → Animation 2D** permet de décrire un sujet, de joindre des documents texte et de choisir le format et la durée. Le studio vous laisse relire les scènes avant de créer la vidéo.
- **Réglages** affiche deux guides courts dans **Scénario** et **Paramètres voix**. Cliquez sur **Ouvrir le guide du scénario** ou **Ouvrir le guide de la voix** pour suivre les étapes détaillées.
- **Guide** reste disponible dans la barre latérale. Ouvrez **Premiers pas**, **Écrire le scénario** ou **Paramètres voix**. Les options avancées restent repliées.
- **Scènes** permet de corriger les textes et de choisir les décors, les expressions et les mouvements. Une demande de réécriture à Claude peut être facturée.
- **Aperçu et export** donne accès à la vidéo, à ses sous-titres et à la couverture. Les détails techniques et la consommation sont regroupés sous les actions.

Au clavier, utilisez Tab et Maj + Tab pour déplacer le focus, puis Entrée ou Espace pour activer une commande. Agrandissez ou réduisez l’interface avec Ctrl et les touches + ou − (Commande sur Mac). Ctrl + 0 rétablit la taille initiale.

### Connecter un serveur vocal local

1. Dans **Paramètres voix**, choisissez **Avec un serveur vocal sur cet ordinateur**. Votre logiciel doit accepter les demandes au format OpenAI Audio Speech sans clé et renvoyer du WAV. Si vous choisissez un logiciel appelé VoiceStudio, vérifiez cette compatibilité dans sa documentation.
2. Lancez le serveur. Avec une adresse comme `http://127.0.0.1:8000/v1/audio/speech`, entrez **8000** dans « Port local ». Le chemin par défaut est `/v1/audio/speech`. Modifiez-le dans les options avancées si nécessaire. N’insérez aucune clé dans ces champs.
3. **Vérifier la connexion** contrôle uniquement que le port répond. Recopiez le nom du modèle installé et celui d’une voix existante que vous avez le droit d’utiliser. Choisissez **Enregistrer et revenir**.
4. Le studio envoie le texte à lire lors de la création et réutilise les enregistrements déjà en cache. Les sous-titres sont répartis selon la durée du son. Si le serveur échoue, le studio affiche l’erreur sans basculer vers ElevenLabs.

### Créer un plan avec Wan 2.2

1. Installez une version récente de ComfyUI sur votre ordinateur et suivez le [guide officiel Wan 2.2](https://docs.comfy.org/tutorials/video/wan/wan2_2) pour **TI2V 5B**. Les trois fichiers requis sont indiqués dans **Réglages → Wan 2.2**. La génération peut nécessiter beaucoup de mémoire graphique.
2. Démarrez ComfyUI. Dans **Réglages → Wan 2.2**, vérifiez le port (8188 par défaut), puis enregistrez les réglages. Le bouton de vérification teste le port sans charger les modèles.
3. Dans un nouveau projet, choisissez **Sujet → Vidéo Wan 2.2**. Décrivez le mouvement, la lumière et le décor. Choisissez le format vertical ou horizontal. Le studio transmet la description à ComfyUI, sans les documents joints au parcours 2D.
4. Ajoutez éventuellement une courte phrase à lire et choisissez sa voix. Vérifiez le service affiché avant de lancer la création. ElevenLabs consomme des crédits. Le calcul du plan peut prendre plusieurs minutes. **Annuler** arrête l’attente dans le studio. Pour arrêter le calcul en cours, utilisez la file de ComfyUI.
5. Le MP4 comporte 121 images à 24 images par seconde (1280 × 704 ou 704 × 1280). Avec une narration, le studio ajoute le son AAC et un fichier SRT distinct. Si la voix dure plus longtemps, la dernière image reste affichée jusqu’à la fin.

Les serveurs locaux et les modèles sont à installer séparément. Les tests automatisés simulent leurs réponses. Un essai avec les modèles réels reste à effectuer.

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

`generate` utilise Claude et peut être facturé. Pour la narration, `generate` et `render` respectent le mode hors ligne puis le serveur vocal local activé. Sinon ils utilisent ElevenLabs, qui consomme des crédits. `--voix-test` force le mode hors ligne pour la narration. Wan est disponible dans l’interface graphique.

## Personnaliser pour une autre entreprise (marque blanche)

**Réglages → Marque et entreprise** (ou la section `[brand]` de `config.toml`) :

| Réglage | Effet |
|---|---|
| Nom de l'entreprise | barre latérale |
| Nom du logiciel | titre de la fenêtre |
| Texte sur la tenue | inscription sur la tenue du personnage (la taille s'adapte aux noms longs) |
| Logo (SVG, PNG ou JPEG) | filigrane et badge de chaque image, insigne sur la tenue, icône de la fenêtre ; il suffit de glisser le fichier sur la fenêtre Réglages. Un PNG à fond transparent donne le meilleur rendu, et la taille est limitée à 10 Mo. Pas encore de logo ? Décrivez-le et cliquez sur « Proposer des logos » : Grok Imagine (xAI, clé `XAI_API_KEY`, environ 0,06 $ pour 3 propositions, coût à accepter) en dessine trois, puis « Utiliser ce logo ». Autre méthode : copier le prompt dans ChatGPT ou Gemini, puis glisser le PNG obtenu. |
| Faits autorisés pour l'IA | seuls faits que l'IA peut affirmer sur l'entreprise |
| Consignes du scénario | le studio utilise les consignes d’origine. Pour une ancienne configuration personnalisée, cliquez sur « Rétablir les consignes d’origine ». |
| Couleur principale et d'accent | thème de l'interface, pastilles de texte, accessoires, décors et mot en cours des sous-titres |
| Tenue (veste, bandes, pantalon, chaussures) | couleurs de la tenue du personnage |

Un texte vide reprend la version d’origine. Personnalisez les faits de marque dans « Informations sur l’entreprise pour le scénario ». Le visage du personnage reste le même ; « Rétablir les couleurs Tobin IA » revient à la charte d'origine. Les couleurs sont refusées si elles ne sont pas au format `#RRGGBB`.

### Créer son propre personnage ou sa mascotte

**Réglages → Personnage ou mascotte** : décrivez la mascotte et/ou ajoutez une photo du visage (JPEG ou PNG, 5 Mo au plus, glisser-déposer accepté), puis « Créer la mascotte avec Claude Haiku ». La photo est envoyée à Anthropic, uniquement pour choisir peau, coiffure, barbe, lunettes et couleurs, après accord de la personne photographiée. Le résultat reste un personnage dessiné, pas un portrait. Accès : clé Anthropic ou Claude Code.

Autre méthode, sans envoi de photo :

1. « Copier le prompt pour ChatGPT ou Gemini », puis collez-le dans l'une de ces IA (le texte est aussi dans `prompts/personnage.md`).
2. L'IA pose ses questions une par une : entreprise, personnalité, peau, coiffure, barbe, lunettes, couleurs de la tenue, texte sur la tenue. Elle résume la mascotte et vous demande de valider.
3. Elle renvoie une fiche JSON : collez-la dans le champ prévu, puis « Appliquer la fiche ». L'aperçu montre toutes les poses et expressions ; « Enregistrer les réglages » la conserve.

La fiche est vérifiée avant usage : options connues seulement (coiffure `none`/`short`/`long`, barbe `none`/`moustache`/`short`), couleurs `#RRGGBB`, texte de 24 caractères au plus. Le personnage reste un dessin animé par le logiciel (poses, expressions, synchronisation des lèvres) : l'application ne génère aucune image du personnage. « Rétablir le personnage Tobin IA » revient au personnage d'origine.

## Choisir le scénario et la voix

Dans **Guide → Écrire le scénario**, choisissez un accès à Claude Opus.

- **Clé personnelle Anthropic**. Ouvrez la console Anthropic depuis le guide, créez une clé dans « API Keys » puis collez-la dans le champ masqué et cliquez sur **Enregistrer la clé**. Chaque demande peut être facturée à l’usage.
- **Claude Code**. Installez le programme et connectez-vous une première fois avec la commande `claude`. Cliquez sur **Rechercher Claude Code**. La détection confirme la présence du programme. L’accès à Opus dépend de votre compte.

Codex est un outil d’OpenAI. L’interface demande de choisir un accès Claude si une ancienne configuration sélectionne Codex. Elle n’envoie pas la demande à un autre modèle. L’ancienne connexion Codex reste présente dans le client en ligne de commande.

Dans **Guide → Paramètres voix**, le mode hors ligne est gratuit. Pour faire lire un texte personnalisé, choisissez **Avec une voix de mon compte ElevenLabs**, enregistrez votre clé, puis cliquez sur **Afficher mes voix** et choisissez une voix autorisée dans la liste. La narration utilise les crédits ElevenLabs. **Enregistrer et revenir** conserve les préférences pour la prochaine ouverture. Lancer la démo active toujours le mode hors ligne.

## Statistiques (Marketing → Statistiques)

Le tableau de bord lit les exports CSV de Meta Business Suite (Instagram et Facebook), YouTube Studio, TikTok Studio et X Analytics. Choisissez le réseau, puis glissez le fichier `.csv` dans la fenêtre ou indiquez son chemin. Chaque colonne de chiffres devient une courbe, avec la première et la dernière date, la dernière valeur et l’évolution sur la période. Le bouton **Prévoir avec Timestral** ajoute 7 pas de prévision : la médiane en pointillés et une bande couvrant 80 % des cas. Le calcul se fait en local (voir ci-dessous). Les données restent dans `stats.json`, dans le dossier de données de l’application. Un nouvel import du même indicateur remplace l’ancien.

**YouTube en direct (lecture seule, gratuit)** : préparez une fois votre accès dans la console Google Cloud. Le guide intégré détaille les étapes : activer YouTube Analytics API et YouTube Data API v3, configurer l’écran de consentement en mode test, puis créer un ID client de type « Application de bureau ». Collez l’ID client, enregistrez le secret dans le trousseau, puis cliquez sur **Connecter YouTube**. Le navigateur ouvre la page de connexion Google, et les 90 derniers jours s’affichent : vues, minutes regardées, abonnés gagnés et perdus, j’aime. L’autorisation reste dans le trousseau. **Déconnecter** la supprime.

**Instagram en direct (compte professionnel, lecture seule, gratuit)** :
1. Dans le tableau de bord Meta, créez une application de type « Entreprise » et ajoutez le produit Instagram.
2. Dans la configuration de l’API avec connexion professionnelle Instagram, cliquez sur **Générer un jeton** à côté de votre compte.
3. Collez le jeton dans **Statistiques → Instagram**, puis cliquez sur **Actualiser Instagram**.

Le studio lit les comptes touchés sur 30 jours et relève le nombre d’abonnés à chaque actualisation. Le jeton est valable 60 jours et il est renouvelé automatiquement à chaque actualisation. Meta interdit de placer le secret de l’application dans un logiciel installé : c’est pourquoi on colle un jeton au lieu de se connecter par une fenêtre.

**Facebook en direct (Page, lecture seule, gratuit)** :
1. Dans l’Explorateur de l’API Graph, générez un jeton avec les autorisations `pages_show_list`, `pages_read_engagement` et `read_insights`.
2. Prolongez ce jeton dans l’outil de débogage des jetons.
3. Interrogez `me/accounts` et copiez le jeton de votre Page. Ce jeton n’expire pas.
4. Collez-le dans **Statistiques → Facebook**, puis cliquez sur **Actualiser Facebook**.

Le studio affiche les abonnés, les vues du contenu, les interactions et les visites de la Page sur 90 jours.

**TikTok en direct (lecture seule, gratuit)** :
1. Sur developers.tiktok.com, créez une application avec Login Kit (plateforme Bureau) et Display API.
2. Déclarez l’adresse de retour `http://127.0.0.1:*/callback/` et les autorisations `user.info.basic`, `user.info.stats` et `video.list`.
3. Collez la clé du client, enregistrez le secret dans le trousseau, puis cliquez sur **Connecter TikTok**.

Le studio relève les abonnés, les j’aime reçus, le nombre de vidéos et les vues des 20 dernières vidéos à chaque actualisation. Le mode Sandbox suffit pour vos propres comptes. Pour vos clients, TikTok doit valider l’application.

**X en direct (lecture seule, payant à l’usage)** :
1. Sur console.x.com, créez une application OAuth 2.0 de type « Native App ». Elle n’a pas de secret.
2. Déclarez exactement l’adresse `http://127.0.0.1:8765/callback`. Le port est modifiable dans le studio.
3. Achetez des crédits et fixez une limite de dépense.
4. Collez l’ID client, cochez l’acceptation des coûts, puis cliquez sur **Connecter X**. La connexion est gratuite.

Chaque **Actualiser X** coûte environ 0,03 $, d’après la grille de X du 17/12/2026. Le studio relève alors les abonnés, le nombre de posts et les impressions des 20 derniers posts.

## Assistant (Marketing → Assistant)

L’assistant analyse vos statistiques et vous conseille. Il ne publie rien.

- **Modèle au choix** :
  - **local et gratuit** : Ollama ou LM Studio, par exemple `ollama pull mistral-small3.2`, puis vous indiquez ce nom. Rien ne quitte l’ordinateur ;
  - **Claude Code** : votre abonnement Claude, sans clé API (lancez `claude` une fois pour vous connecter). La question, la mémoire et le résumé des statistiques partent chez Anthropic ;
  - **Mistral** ou **Claude** par API, avec chaque question facturée. La question, la mémoire et le résumé des statistiques sont alors envoyés au fournisseur.
- **Pas de bascule** : il n’y a jamais de passage automatique d’un modèle à un autre. Le scénario des vidéos reste écrit par Claude Opus.
- **Contexte** : il reçoit le résumé de l’écran Statistiques et les prévisions Timestral déjà calculées.
- **Mémoire** : il retient ce qu’il apprend sur votre activité. Chaque élément reste visible et peut être oublié, et vous pouvez effacer la conversation.
- **Dictée** : activez Voxtral (Réglages → Mistral), puis cliquez sur **Parler au micro** et sur **Arrêter et transcrire**. Vous pouvez aussi glisser un fichier audio. La transcription remplit la question, que vous relisez avant de l’envoyer. L’enregistrement reste en mémoire, est limité à 5 minutes et n’est jamais écrit sur le disque. Sur Mac, macOS demande l’autorisation d’accès au micro à la première utilisation.

## Mistral : Voxtral et Timestral (facultatif)

Dans **Réglages → Mistral** (désactivé par défaut) :

- **Voxtral** transcrit ce que vous dites à l’assistant. Il fonctionne avec l’**API Mistral**, qui demande la clé `MISTRAL_API_KEY` ou le trousseau, et chaque minute d’audio est facturée. Il fonctionne aussi avec un **serveur local** compatible OpenAI sur 127.0.0.1, sans clé. Exemple : `vllm serve mistralai/Voxtral-Mini-3B-2507 …`, avec une carte graphique d’environ 10 Go. Voxtral ne sert qu’à la transcription : il ne crée ni ne clone aucune voix. Pour l’essayer : `tobin-studio transcrire note.wav`.
- **Timestral** prévoit l’évolution d’une série de chiffres, en local, sur le processeur. Pour l’installer : `pip install git+https://github.com/mistralai/timestral.git`. Le modèle par défaut est `mistralai/Timestral-28M`, téléchargé une fois. Pour l’essayer : `tobin-studio prevoir chiffres.csv --horizon 7`, avec une valeur par ligne (pour un fichier CSV, la dernière colonne numérique est utilisée). Mistral ne propose pas d’API publique pour Timestral.

Timestral sert dans l’écran Statistiques et Voxtral dans l’Assistant.

## Clés API

Jamais dans le code ni dans `config.toml`. Deux possibilités :

- **Guide → Écrire le scénario ou Paramètres voix → Enregistrer la clé** (Trousseau macOS, Gestionnaire d'identification Windows, Secret Service Linux) ;
- ou les variables d'environnement `ANTHROPIC_API_KEY`, `ELEVENLABS_API_KEY` et `MISTRAL_API_KEY`, qui ont priorité.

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
- Dans le mode 2D, tout est dessiné en SVG puis rendu par `resvg`.

## Tests

```bash
cargo test --workspace --release
```

Ils couvrent la validation (12 JSON invalides refusés), le prompt système transmis à l'identique, les réparations et le refus de Claude (serveur simulé), ElevenLabs (décodage, 401/402/429, cache sans nouvel appel), les sous-titres, les visèmes, l'identité du personnage dans chaque pose, la présence du logo, le rendu déterministe, la démo MP4 9:16 et 16:9 contrôlée par FFprobe et l'annulation propre. Les tests locaux vérifient également la requête vocale WAV, le suivi des tâches ComfyUI et l’assemblage du plan avec ou sans narration. Aucun test n’appelle les API réelles.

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
- Le disque universel de test a été assemblé sous Linux. Sur un Mac, il reste à vérifier l’ouverture, le trousseau et l’export hors ligne avec les outils intégrés. Les essais sur un PC Windows restent aussi à réaliser.

## Passation

- Code : `crates/studio-core` (modèle, validation, Claude, ElevenLabs, cache), `crates/studio-render` (rig, scènes, FFmpeg), `crates/studio-app` (interface et CLI).
- Les faits de marque et les réglages sont personnalisables. Conserver `prompts/systeme-video.md` à l’identique.
- Démo hors ligne : `examples/demo/` (narration de test régénérable avec `examples/demo/make_fixtures.sh`, qui nécessite espeak-ng).
