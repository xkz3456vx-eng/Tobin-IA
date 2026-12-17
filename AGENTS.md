# Tobin IA Vidéo Studio — note de passation (pour Codex et tout autre agent)

Application de bureau Rust (eframe/egui, interface en français). Le parcours 2D transforme un sujet en animation avec scènes modifiables (MP4 H.264/AAC, 9:16 ou 16:9, avec SRT). Sur demande explicite de l’utilisateur, un deuxième parcours produit un plan Wan 2.2 à partir d’une description saisie directement. L’utilisateur publie lui-même.

Branche de travail : `claude/trusting-einstein-b7dfiy`. Langue : français pour l'interface, la doc et les messages à l'utilisateur.

## Règles non négociables (demandées par l'utilisateur)

- **Aucune publication** : ni comptes sociaux, ni OAuth, ni planification, ni envoi de fichier. L'app n'envoie rien après l'export.
- **Claude Opus uniquement** pour le scénario/storyboard ; l'identifiant du modèle est configurable ; **jamais de repli silencieux vers Sonnet** (pas de `fallbacks` côté serveur). Un refus est affiché tel quel.
- **Narration** avec une voix existante et autorisée. Choix explicite entre ElevenLabs et un serveur local compatible OpenAI Audio Speech sans clé (sortie WAV). Mode hors ligne disponible. Aucune création ni aucun clonage de voix. Aucun repli automatique sur un service payant.
- **Animation 2D** par rig SVG local uniquement. **Vidéo Wan 2.2** sur choix explicite via ComfyUI local. Seule la description du plan va dans le graphe Wan. Aucun document, scénario, prompt système ou texte de narration à joindre à cette demande. Aucun autre générateur.
- `prompts/systeme-video.md` est envoyé **mot pour mot** dans le champ système (`SYSTEM_PROMPT` via `include_str!` dans `studio-core/src/claude.rs`). Le sujet et les documents passent **à part** comme données utilisateur (balises `<sujet>`, `<document>`, `<demande>`, `</` neutralisé), jamais concaténés au prompt système. Ne pas modifier ce prompt sans demande explicite.
- La sortie de Claude est du JSON validé (JSON Schema `schemas/storyboard.schema.json`, puis serde `deny_unknown_fields`, puis règles Rust). Pas de SVG libre, pas de code, pas de `custom_svg`/`photo`.
- **Clés** : uniquement trousseau système ou variables `ANTHROPIC_API_KEY` / `ELEVENLABS_API_KEY`. Jamais dans le code, la config, les logs, les messages d'erreur ni la conversation. **Aucun appel payant sans accord explicite de l'utilisateur.**
- Ne pas committer les photos du directeur ni les captures des sites concurrents.
- Relancer les tests après modification. L’utilisateur a retiré l’audit de sécurité du périmètre de cette intervention. Les pistes historiques ci-dessous restent ouvertes.
- Pas de Wine : paquets Mac et Windows natifs uniquement.

## Architecture

Workspace Cargo, 3 crates :
- `crates/studio-core` : modèle, validation, config, secrets (trousseau), clients Claude (API + CLI Claude Code + CLI Codex), ElevenLabs, services locaux (`local.rs`), cache audio (SHA-256), texte/sous-titres/visèmes, timeline, projet.
- `crates/studio-render` : rig du personnage (`rig.rs`), compilateur de scène (`scene.rs`), rastérisation resvg (`raster.rs`), FFmpeg/FFprobe (`ffmpeg.rs`), pipeline 2D (`pipeline.rs`), assemblage d’un plan Wan (`clip.rs`).
- `crates/studio-app` : interface egui (`ui.rs`) et CLI clap (binaire `tobin-studio`).

Fichiers clés : `prompts/systeme-video.md`, `prompts/personnage.md`, `schemas/storyboard.schema.json`, `tobin_facts.md` (faits de marque validés), `config.example.toml`, `assets/` (logo, rig, polices OFL), `examples/demo/` (storyboard + audio de test espeak-ng), `packaging/{macos,windows}/`, `.github/workflows/ci.yml`, `README.fr.md`.

## Ce qui est fait (vérifié sous Linux)

- Disque de test macOS 0.1.0 construit par compilation croisée Rust, Zig et rust-lld pour arm64 et x86_64. Assemblage universel, signature ad hoc avec rcodesign, volume HFS+ et compression UDIF. En raison du refus HTTP 403 du serveur prévu pour FFmpeg 9.1, le paquet utilise explicitement le lot `ffmpeg-static` b6.1.1 avec empreintes épinglées. Minimum pour cet ensemble, macOS 12 sur Apple Silicon et 11 sur Intel.
- Disque relu avec libdmg et 7-Zip, tests d’intégrité et fsck.hfsplus réussis. Vérification du lien /Applications, de la disposition Finder, des binaires universels et des empreintes SHA-256 des pages et ressources signées. `rcodesign verify` signale un bloc CMS vide pour les signatures ad hoc sans certificat. Validation par macOS toujours nécessaire. Formatage, Clippy et 48 tests Linux réussis, un test facultatif ignoré.
- Fabrication native améliorée dans `packaging/macos/build-dmg.sh` avec guide HTML, disposition Finder facultative via ds-store, vérification des architectures, de la signature et du disque monté, empreinte SHA-256. La CI macOS prépare aussi la disposition et joint l’empreinte à l’artefact.

- Connecteurs locaux limités à 127.0.0.1 sans clé ni redirection. Tests avec serveurs HTTP simulés pour la voix WAV et la file ComfyUI (Wan 2.2 TI2V 5B). Assemblage FFmpeg et contrôle FFprobe exécutés avec un MP4 de test, en silence et avec une piste WAV en cache plus longue que le plan. Les sous-titres du plan parlé sont dans un SRT distinct.

- Démo hors ligne de 16,6 s (9:16 et 16:9), contrôlée par FFprobe (dimensions, codecs, durée ±0,2 s), SRT exporté.
- Accueil avec personnage personnalisé, création et démo directe, raccourcis et projets récents. Sélecteur Animation 2D ou Vidéo Wan 2.2 dans Sujet. Réglages par onglets et guides intégrés avec test du port local. Guide en trois onglets, choix de l’accès Claude et de la voix, commandes de scène en français. Les détails techniques restent repliés.
- Dans l’interface, scénario par Claude Opus via clé Anthropic ou Claude Code. Les anciennes configurations Codex ou avec consignes modifiées demandent une correction explicite. Le client et la CLI conservent leurs possibilités historiques, y compris Codex. Ne pas les utiliser pour écrire le scénario avec un autre modèle.
- Les réglages affichent des guides courts dans « Scénario » et « Paramètres voix » et donnent accès aux deux guides détaillés. Le nom ElevenLabs désigne l’une des options de narration.
- Voix hors ligne mémorisable même si une voix ElevenLabs est configurée. Seule la démo dispose d’enregistrements fournis. Les nouveaux textes restent silencieux hors ligne.
- **Marque blanche** : nom, produit, texte de tenue, logo SVG, faits de marque et six couleurs. Le guide permet de revenir aux consignes d’origine depuis les réglages de marque.
- **Personnage/mascotte personnalisable** : prompt à copier vers ChatGPT/Gemini (`prompts/personnage.md`), fiche JSON collée puis validée (peau, coiffure, barbe, lunettes, couleurs, texte de tenue ≤ 24 car.).
- Audit de sécurité (relecture des 6 unités + second contrôle) : 2 constats confirmés et corrigés (FFmpeg Windows épinglé 8.1 + SHA-256 ; aperçu hors du dossier temporaire partagé) + durcissements (fichiers temporaires exclusifs ; logo SVG sans accès aux fichiers locaux, test de non-régression).
- Sous Linux après la refonte et les connecteurs, 48 tests réussis et le test facultatif de rendu réussi séparément. Captures vérifiées avec eframe sur affichage virtuel Linux pour l’accueil, le sujet 2D, les scènes, les réglages, les paramètres voix et les deux écrans Wan. Formatage, Clippy avec avertissements interdits et compilation release réussis. Version précédente vérifiée au clavier (Tab, Entrée et zoom). Restent le lecteur d’écran et les vérifications sur macOS et Windows pour cette version.
- Paquet Windows natif construit par cross-compilation (`packaging/windows/build-zip.sh`, FFmpeg inclus).

## Ce qui n'est PAS vérifié ou reste à faire

1. **Aucun lancement sur un vrai Mac**. Tester le disque de compilation croisée dans le Finder sur Apple Silicon et Intel, contrôler avec `codesign --verify --deep --strict` et essayer la démo hors ligne depuis Applications. La signature ad hoc ne vaut ni identité Developer ID ni notarisation. Exécuter également `packaging/macos/build-dmg.sh` sur macOS pour valider la chaîne native avec hdiutil.
2. **Windows jamais lancé sur un vrai PC.**
3. **CI GitHub Actions** : tous les workflows échouent au démarrage car le compte GitHub est verrouillé pour un problème de facturation (« account is locked due to a billing issue »). À débloquer par l'utilisateur (github.com/settings/billing). Une fois débloqué : relancer la CI et vérifier les artefacts `.dmg`, `.zip` Windows, archive Linux.
4. **Parcours réel jamais exécuté** : appels réels à Claude (API, Claude Code, Codex) et à ElevenLabs. Le test ElevenLabs doit être fait par l'utilisateur avec sa clé (Guide → Paramètres voix → Avec une voix de mon compte ElevenLabs → Afficher mes voix). Il faut aussi un `voice_id` et valider à l'écoute la prononciation de « Tobin IA ».
   Le serveur vocal réel reste à choisir et à essayer. Ne pas annoncer une compatibilité générale avec les logiciels nommés VoiceStudio. Il reste à exécuter le graphe Wan avec ComfyUI et ses modèles sur une machine adaptée. La vérification du port seul ne valide aucun modèle.
5. **Audit de sécurité partiel** : seule la version réduite a tourné. Restent la passe transversale, la recherche de variantes, la vérification d'atteignabilité des 9 alertes de dépendances (7 « non maintenu », 2 risques de blocage dans `quick-xml` 0.30 via accessibilité Linux `accesskit_unix`), et ces pistes ouvertes : limites de taille/profondeur/nombre de scènes d'un storyboard avant parsing et rendu ; `Event::Frames` avec `total == 0` (division dans `main.rs`) ; échappement `esc()` de tous les champs texte ; validation de l'alignement audio lu depuis le cache disque ; panique possible dans `ui.rs` (`Msg::Scene` indexe `sb.scenes[i]` si des scènes sont supprimées pendant une requête).
6. Personnage limité à un humain (pas d'animal ni de robot).
7. Dépendance Linux à l'exécution : `libxkbcommon-x11-0`. FFmpeg doit être installé séparément sous Linux (inclus dans les paquets Mac et Windows).

## Commandes

```bash
cargo run --release -p studio-app                       # interface
./target/release/tobin-studio demo --format 9:16 --out out/demo_9x16.mp4
./target/release/tobin-studio generate --sujet "…" --format 9:16 --duree 45   # appelle l'IA configurée (coût)
cargo test --workspace --release
cargo clippy --workspace --release -- -D warnings
cargo fmt --all --check
./packaging/windows/build-zip.sh    # zip Windows (cross-compilation mingw)
./packaging/macos/build-dmg.sh      # À LANCER SUR UN MAC
TOBIN_FFMPEG_SOURCE=ffmpeg-static ./packaging/macos/build-dmg.sh  # variante explicite
```

## Pièges connus

- Ne pas utiliser `--bare` avec `claude -p` : il ignore le trousseau.
- ureq 2 ignore `NO_PROXY` : le proxy n'est appliqué que pour les URL https (`http_agent`).
- Sous Xvfb sans gestionnaire de fenêtres : `xdotool windowfocus --sync` avant de taper.
- Glyphes manquants dans egui : éviter ✕ et ⧉ (utiliser « × » et du texte).
- Les mocks de test positionnent de fausses clés ; ne jamais logguer une clé (`redact()`).
