# Tobin IA Vidéo Studio — note de passation (pour Codex et tout autre agent)

Application de bureau Rust (eframe/egui, interface en français) : l'utilisateur saisit un sujet, l'app produit **une** vidéo 2D animée (MP4 H.264/AAC, 9:16 ou 16:9, + SRT). Elle laisse relire et modifier le scénario ou une scène avant l'export. L'utilisateur publie lui-même.

Branche de travail : `claude/trusting-einstein-b7dfiy`. Langue : français pour l'interface, la doc et les messages à l'utilisateur.

## Règles non négociables (demandées par l'utilisateur)

- **Aucune publication** : ni comptes sociaux, ni OAuth, ni planification, ni envoi de fichier. L'app n'envoie rien après l'export.
- **Claude Opus uniquement** pour le scénario/storyboard ; l'identifiant du modèle est configurable ; **jamais de repli silencieux vers Sonnet** (pas de `fallbacks` côté serveur). Un refus est affiché tel quel.
- **ElevenLabs uniquement** pour la narration, avec un `voice_id` existant et autorisé. L'app ne crée ni ne clone de voix. Les horodatages audio calent lèvres et sous-titres.
- **Aucun générateur d'images ou de vidéos**, pas d'avatar photoréaliste. Le personnage est un rig SVG animé localement.
- `prompts/systeme-video.md` est envoyé **mot pour mot** dans le champ système (`SYSTEM_PROMPT` via `include_str!` dans `studio-core/src/claude.rs`). Le sujet et les documents passent **à part** comme données utilisateur (balises `<sujet>`, `<document>`, `<demande>`, `</` neutralisé), jamais concaténés au prompt système. Ne pas modifier ce prompt sans demande explicite.
- La sortie de Claude est du JSON validé (JSON Schema `schemas/storyboard.schema.json`, puis serde `deny_unknown_fields`, puis règles Rust). Pas de SVG libre, pas de code, pas de `custom_svg`/`photo`.
- **Clés** : uniquement trousseau système ou variables `ANTHROPIC_API_KEY` / `ELEVENLABS_API_KEY`. Jamais dans le code, la config, les logs, les messages d'erreur ni la conversation. **Aucun appel payant sans accord explicite de l'utilisateur.**
- Ne pas committer les photos du directeur ni les captures des sites concurrents.
- Après chaque modification importante : audit de sécurité (skill Cloudflare `security-audit`), corriger les failles confirmées, relancer tests et non-régression ; ne pas considérer une tâche terminée tant qu'une faille critique confirmée reste ouverte.
- Pas de Wine : paquets Mac et Windows natifs uniquement.

## Architecture

Workspace Cargo, 3 crates :
- `crates/studio-core` : modèle, validation, config, secrets (trousseau), clients Claude (API + CLI Claude Code + CLI Codex), ElevenLabs, cache audio (SHA-256), texte/sous-titres/visèmes, timeline, projet.
- `crates/studio-render` : rig du personnage (`rig.rs`), compilateur de scène (`scene.rs`), rastérisation resvg (`raster.rs`), FFmpeg/FFprobe (`ffmpeg.rs`), pipeline (`pipeline.rs`).
- `crates/studio-app` : interface egui (`ui.rs`) et CLI clap (binaire `tobin-studio`).

Fichiers clés : `prompts/systeme-video.md`, `prompts/personnage.md`, `schemas/storyboard.schema.json`, `tobin_facts.md` (faits de marque validés), `config.example.toml`, `assets/` (logo, rig, polices OFL), `examples/demo/` (storyboard + audio de test espeak-ng), `packaging/{macos,windows}/`, `.github/workflows/ci.yml`, `README.fr.md`.

## Ce qui est fait (vérifié sous Linux)

- Démo hors ligne de 16,6 s (9:16 et 16:9), contrôlée par FFprobe (dimensions, codecs, durée ±0,2 s), SRT exporté.
- Accueil avec sélecteur « Essayer la démo » / « Créer ma vidéo » et vignettes locales. Guide en trois onglets, choix de l’accès Claude et de la voix, commandes de scène en français. Les détails techniques restent repliés.
- Dans l’interface, scénario par Claude Opus via clé Anthropic ou Claude Code. Les anciennes configurations Codex ou avec consignes modifiées demandent une correction explicite. Le client et la CLI conservent leurs possibilités historiques, y compris Codex. Ne pas les utiliser pour écrire le scénario avec un autre modèle.
- Les réglages affichent des guides courts dans « Scénario » et « Paramètres voix » et donnent accès aux deux guides détaillés. Le nom ElevenLabs désigne le service de narration.
- Voix hors ligne mémorisable même si une voix ElevenLabs est configurée. Seule la démo dispose d’enregistrements fournis. Les nouveaux textes restent silencieux hors ligne.
- **Marque blanche** : nom, produit, texte de tenue, logo SVG, faits de marque et six couleurs. Le guide permet de revenir aux consignes d’origine depuis les réglages de marque.
- **Personnage/mascotte personnalisable** : prompt à copier vers ChatGPT/Gemini (`prompts/personnage.md`), fiche JSON collée puis validée (peau, coiffure, barbe, lunettes, couleurs, texte de tenue ≤ 24 car.).
- Audit de sécurité (relecture des 6 unités + second contrôle) : 2 constats confirmés et corrigés (FFmpeg Windows épinglé 8.1 + SHA-256 ; aperçu hors du dossier temporaire partagé) + durcissements (fichiers temporaires exclusifs ; logo SVG sans accès aux fichiers locaux, test de non-régression).
- Linux, avant les changements d’interface, les 39 tests passaient. Après les changements, 42 tests réussis, dont 3 sur les choix du guide, 1 contrôle visuel facultatif ignoré. Formatage, Clippy avec avertissements interdits et compilation release réussis. Vérification graphique de l’accueil, du guide, de Tab, Entrée et du zoom, puis export hors ligne de 16,6 s en 1080 × 1920. Restent le lecteur d’écran et les vérifications sur macOS et Windows pour cette version.
- Paquet Windows natif construit par cross-compilation (`packaging/windows/build-zip.sh`, FFmpeg inclus).

## Ce qui n'est PAS vérifié ou reste à faire

1. **Mac jamais compilé ni lancé** : `packaging/macos/build-dmg.sh` (app universelle arm64+x86_64, FFmpeg épinglé par SHA-256, icns, signature ad hoc, hdiutil) doit être exécuté sur un vrai Mac. L'app n'est pas signée : au premier lancement, Réglages Système → Confidentialité et sécurité → « Ouvrir quand même ».
2. **Windows jamais lancé sur un vrai PC.**
3. **CI GitHub Actions** : tous les workflows échouent au démarrage car le compte GitHub est verrouillé pour un problème de facturation (« account is locked due to a billing issue »). À débloquer par l'utilisateur (github.com/settings/billing). Une fois débloqué : relancer la CI et vérifier les artefacts `.dmg`, `.zip` Windows, archive Linux.
4. **Parcours réel jamais exécuté** : appels réels à Claude (API, Claude Code, Codex) et à ElevenLabs. Le test ElevenLabs doit être fait par l'utilisateur avec sa clé (Guide → Paramètres voix → Avec une voix de mon compte ElevenLabs → Afficher mes voix). Il faut aussi un `voice_id` et valider à l'écoute la prononciation de « Tobin IA ».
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
```

## Pièges connus

- Ne pas utiliser `--bare` avec `claude -p` : il ignore le trousseau.
- ureq 2 ignore `NO_PROXY` : le proxy n'est appliqué que pour les URL https (`http_agent`).
- Sous Xvfb sans gestionnaire de fenêtres : `xdotool windowfocus --sync` avant de taper.
- Glyphes manquants dans egui : éviter ✕ et ⧉ (utiliser « × » et du texte).
- Les mocks de test positionnent de fausses clés ; ne jamais logguer une clé (`redact()`).
