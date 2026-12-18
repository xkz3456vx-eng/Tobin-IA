# Tobin IA Vidéo Studio — note de passation (pour Codex et tout autre agent)

Application de bureau Rust (eframe/egui, interface en français). Le parcours 2D transforme un sujet en animation avec scènes modifiables (MP4 H.264/AAC, 9:16 ou 16:9, avec SRT). Sur demande explicite de l’utilisateur, un deuxième parcours produit un plan Wan 2.2 à partir d’une description saisie directement. L’utilisateur publie lui-même.

Branches : `claude/trusting-einstein-b7dfiy` (historique Codex) et `claude/admiring-allen-shw01i` (session Claude du 17/12/2026, partie de 37850d1). Langue : français pour l'interface, la doc et les messages à l'utilisateur.

## Règles non négociables (demandées par l'utilisateur)

- **Aucune publication** : ni planification, ni envoi de fichier. L'app n'envoie rien après l'export. **Exception décidée par l'utilisateur le 17/12/2026** (« Connecteur YouTube ») : OAuth en **lecture seule** pour YouTube Analytics (portées `yt-analytics.readonly` et `youtube.readonly`). Même décision pour Instagram (« Connecteur Instagram ») : lecture seule par jeton du tableau de bord Meta (`instagram_business_basic` et `instagram_business_manage_insights`). Même décision pour Facebook (« Connecteur Facebook ») : lecture seule des statistiques d'une Page par jeton de Page (`pages_show_list`, `pages_read_engagement` et `read_insights`). Même décision pour TikTok (« Connecteur TikTok ») : lecture seule (`user.info.basic`, `user.info.stats` et `video.list`). Même décision pour X (« Connecteur X ») : lecture seule (`tweet.read`, `users.read` et `offline.access`). Les portées de publication sont exclues partout. Aucun autre compte social ne doit être connecté, et rien ne doit être publié, sans un nouvel accord explicite.
- **Claude Opus uniquement** pour le scénario/storyboard ; l'identifiant du modèle est configurable ; **jamais de repli silencieux vers Sonnet** (pas de `fallbacks` côté serveur). Un refus est affiché tel quel.
  - **Exception pour l'assistant marketing uniquement**, décidée par l'utilisateur le 17/12/2026 (« choisir le modèle, LLM ouvert ou fermé », puis « Assistant ») : modèle local compatible OpenAI, Mistral ou Claude, au choix de l'utilisateur.
  - L'assistant n'écrit jamais de storyboard et n'envoie jamais `prompts/systeme-video.md`. Il utilise `prompts/assistant.md`.
  - Aucun repli d'un fournisseur vers un autre.
  - L'assistant peut aussi passer par **Claude Code** (abonnement, sans clé), sur demande du 18/12/2026 (« pour l'assistant ça doit utiliser Claude Code aussi »). Il garde son propre prompt (`claude::claude_code_chat`).
  - **Exception pour la fiche de la mascotte**, décidée par l'utilisateur le 17/12/2026 (« la génération de la mascotte ou du personnage ça doit se faire avec Haïku de Claude Code directement intégré à l'app ») : modèle `claude.character_model` (`claude-haiku-5-5` par défaut), uniquement pour la fiche JSON du personnage. Le scénario n'utilise jamais ce modèle.
- **Narration** avec une voix existante et autorisée. Choix explicite entre ElevenLabs et un serveur local compatible OpenAI Audio Speech sans clé (sortie WAV). Mode hors ligne disponible. Aucune création ni aucun clonage de voix. Aucun repli automatique sur un service payant.
- **Animation 2D** par rig SVG local uniquement. **Vidéo réaliste** sur choix explicite. **Décision de l'utilisateur du 17/12/2026** (« pour les vidéos réalistes la personne a le choix entre Wan, Veo/Flow et Grok ») : Wan 2.2 via ComfyUI local, Google (Gemini Omni Flash, remplaçant officiel de Veo dans l'API Gemini), Grok Imagine (xAI), ou un MP4 importé (créé dans Flow ou ailleurs). Seule la description du plan est envoyée au moteur : aucun document, scénario, prompt système ni texte de narration. Les moteurs payants exigent l'acceptation du coût affiché. Aucun autre générateur. **Exception du 18/12/2026** (« Faire les deux ») : le **logo** peut être dessiné par Grok Imagine image (xAI, payant, coût accepté), à partir du seul nom de l'entreprise et de la description saisie.
- `prompts/systeme-video.md` est envoyé **mot pour mot** dans le champ système (`SYSTEM_PROMPT` via `include_str!` dans `studio-core/src/claude.rs`). Le sujet et les documents passent **à part** comme données utilisateur (balises `<sujet>`, `<document>`, `<demande>`, `</` neutralisé), jamais concaténés au prompt système. Ne pas modifier ce prompt sans demande explicite.
- La sortie de Claude est du JSON validé (JSON Schema `schemas/storyboard.schema.json`, puis serde `deny_unknown_fields`, puis règles Rust). Pas de SVG libre, pas de code, pas de `custom_svg`/`photo`.
- **Clés** : uniquement le trousseau système ou les variables `ANTHROPIC_API_KEY`, `ELEVENLABS_API_KEY`, `MISTRAL_API_KEY`, `GOOGLE_CLIENT_SECRET`, `YOUTUBE_REFRESH_TOKEN`, `INSTAGRAM_ACCESS_TOKEN`, `FACEBOOK_PAGE_TOKEN`, `TIKTOK_CLIENT_SECRET`, `TIKTOK_REFRESH_TOKEN`, `X_REFRESH_TOKEN`, `GEMINI_API_KEY` et `XAI_API_KEY`. L'autorisation YouTube est écrite dans le trousseau par la connexion. Jamais dans le code, la config, les logs, les messages d'erreur ni la conversation. **Aucun appel payant sans accord explicite de l'utilisateur.**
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

## Session du 17/12/2026 (Claude, sous Linux, aucun Mac disponible)

- Dépôt contrôlé : HEAD 37850d1, arbre propre, `trusting-einstein` et `admiring-allen` identiques au départ. Aucun .dmg présent dans le conteneur, donc **aucun test macOS**.
- Prérequis de compilation Linux : `libdbus-1-dev`, `pkg-config` et, depuis le micro, `libasound2-dev` (sinon `libdbus-sys` ou `alsa-sys` échoue).
- `cargo fmt --check` OK, `cargo clippy --workspace --release -D warnings` OK, `cargo test --workspace --release` : **49 réussis, 1 ignoré**.
- Démo CLI hors ligne 9:16 (1080×1920) et 16:9 (1920×1080) : H.264 + AAC, 16,55 s selon FFprobe, SRT produit.
- Scripts de paquet : `bash -n` et `shellcheck -S warning` OK pour `build-dmg.sh`, `fetch-static.sh` et `build-zip.sh`. `finder-layout.py` compile. Le plist indique `LSMinimumSystemVersion` 12.0 pour arm64 et 11.0 pour x86_64, comme le README.
- GitHub, consulté par API le 17/12/2026 : 0 release, 0 artefact. Les 3 dernières exécutions de la CI (`trusting-einstein`, dernière à 07:46 UTC) n'ont pas démarré : « account is locked due to a billing issue ». Aucun .dmg n'est donc téléchargeable.
- Le correctif de `ui.rs` est compilé et validé par Clippy, mais il n'a pas été essayé dans l'interface : il reste à vérifier sur un écran réel.
- Contrôles `esc()` : `{family}` ne reçoit que des constantes (`Inter`, `Space Grotesk`), et aucun attribut SVG du rendu n'est entre guillemets simples.
- Sécurité, deux constats **confirmés et corrigés** :
  1. `ui.rs` : le menu Actions reste actif pendant une requête au réalisateur. Supprimer ou déplacer une scène faisait paniquer `sb.scenes[i]` ou écrasait une autre scène. La requête emporte maintenant la scène d'origine, et la réponse n'est appliquée que si la scène est inchangée. Sinon, un message est affiché.
  2. `voice.rs` : l'alignement relu depuis le cache disque n'était pas filtré par `is_consistent()`, et un JSON incohérent faisait paniquer `text::words()`. Le filtre est ajouté et couvert par le test `damaged_cached_alignment_is_ignored`.
- Pistes examinées sans faille confirmée :
  - `Event::Frames` avec `total == 0` : aucun événement n'est émis quand `total == 0`, la piste est donc inatteignable.
  - `esc()` échappe `& < > "`, et tous les attributs sont entre guillemets doubles.
  - Le schéma impose `#RRGGBB` aux couleurs, et le logo est une URI `data:` base64.
  - Limites du storyboard : schéma ≤ 40 scènes, champs bornés, profondeur serde_json ≤ 128. La taille brute d'un fichier passé à la CLI n'est pas limitée, mais il s'agit d'un fichier local.
  - `project.json` est relu sans `validate_storyboard` : faible gravité, à traiter sur demande.
  - `quick-xml` 0.30 n'est atteint que sous Linux, par `accesskit_unix` → `atspi` → `zbus-lockstep`.

## Mistral : Voxtral et Timestral (17/12/2026, accord de l'utilisateur : « crée la possibilité »)

- `crates/studio-core/src/mistral.rs`, avec les sections `[voxtral]` et `[timestral]` de la configuration. `KeyKind::Mistral` lit `MISTRAL_API_KEY` ou le trousseau. L'interface a un onglet Réglages → Mistral (`ui/mistral.rs`). La CLI propose `transcrire <audio>` et `prevoir <fichier> --horizon N`.
- **Voxtral** fait uniquement de la transcription : POST multipart `/v1/audio/transcriptions` vers l'API Mistral (`voxtral-mini-transcribe-3`, Bearer) ou vers un serveur local sur 127.0.0.1 sans clé (vLLM, `mistralai/Voxtral-Mini-3B-2507`). Aucune relance automatique, car elle serait facturée deux fois. La clé est masquée par `redact`, et le nom de fichier est réduit à `audio.<ext>`. Désactivé par défaut. Testé avec des serveurs simulés. **Aucun appel réel à l'API ni à un serveur vLLM réel n'a été fait.**
- **Timestral** tourne en local uniquement, car aucune API publique n'a été trouvée. Le script `scripts/timestral_forecast.py` est intégré par `include_str!` et lancé par `python -I -c`, avec du JSON sur stdin et stdout. Il a un délai maximal et lit stderr dans un thread. **Vérifié de bout en bout le 17/12/2026** dans un venv Linux (torch CPU, `timestral` depuis GitHub, `Timestral-28M` téléchargé) : prévision de 7 pas en 6 s.
- Timestral est utilisé par l’écran Statistiques et Voxtral par l’Assistant (dictée par fichier).
- Tests : 53 réussis, 1 ignoré.

## Tableau de bord des statistiques (17/12/2026, demande « Stats »)

- `studio-core/src/stats.rs` lit les CSV exportés par les réseaux, sans OAuth ni connexion de compte. Il détecte le séparateur (`,`, `;` ou tabulation) et gère les guillemets, la virgule décimale française, les espaces de milliers et `%`. Il ignore le BOM et les lignes `sep=`. Une colonne est retenue si au moins 80 % de ses cellules sont numériques. Limites : 20 Mo et 100 000 lignes. Persistance dans `<data_dir>/stats.json` par écriture atomique. `merge` remplace un indicateur réimporté.
- `studio-app/src/ui/stats.rs` ajoute l'écran Marketing → Statistiques. On y importe un fichier par chemin ou par glisser-déposer. Le graphique est dessiné directement par le painter egui, sans dépendance ajoutée. La prévision Timestral (7 pas) est calculée dans un thread via `spawn` et `Msg::Forecast`.
- **Vérifié sous Xvfb** : import d'un CSV de type Meta (60 lignes, 2 indicateurs), puis prévision Timestral réelle affichée dans l'interface. Captures non versionnées. Il reste à essayer de vrais exports de chaque réseau : les formats varient, et les cellules sur plusieurs lignes ne sont pas gérées.
- Connecteurs directs (OAuth, API) : non faits. Il faut une application développeur par réseau (Meta, Google, TikTok, X), et l'API X est payante. Ils contredisent aussi la règle « Aucune publication… ni OAuth », que l'utilisateur doit lever explicitement.
- Tests : 55 réussis, 1 ignoré.

## Connecteur YouTube Analytics (17/12/2026, demande « Connecteur YouTube »)

- `studio-core/src/youtube.rs` implémente OAuth 2.0 pour application de bureau, conforme à la doc Google consultée le 17/12/2026. Le serveur d'écoute sur `127.0.0.1` choisit un port libre et ne sert qu'une seule redirection, avec un délai de 5 minutes et l'annulation prise en charge.
  - PKCE S256 (`getrandom`) et vérification du `state`.
  - Portées en lecture seule : `yt-analytics.readonly` et `youtube.readonly`, cette dernière étant désormais exigée par `reports.query`.
  - Le secret du client et le jeton de rafraîchissement restent dans le trousseau. Les messages d'erreur passent par `redact`.
- Données récupérées : `reports.query` avec `ids=channel==MINE`, `dimensions=day`, et les indicateurs vues, minutes regardées, abonnés gagnés, abonnés perdus et j'aime sur 90 jours. Elles sont converties en `stats::Series` et fusionnées dans `stats.json`. Dépendances directes ajoutées : `getrandom` 0.2 et `url` 2, déjà présentes dans l'arbre.
- L'interface ajoute une section dans Statistiques : guide Google Cloud, ID client (stocké dans la config, car ce n'est pas un secret), secret enregistré dans le trousseau, boutons Connecter, Actualiser et Déconnecter. Le navigateur est ouvert par `open_path`.
- Tests sur serveurs simulés, avec un « navigateur » simulé qui suit la redirection : PKCE, échange du code, rafraîchissement, requête de rapport, `invalid_grant` expliqué sans divulguer le secret, `state` refusé, dates calculées sans chrono. **Aucun appel réel à Google** : il faut un client OAuth créé par l'utilisateur. L'ouverture du navigateur n'a pas été testée, car le conteneur n'en a pas.
- Tests : 58 réussis, 1 ignoré.

## Connecteur Instagram (17/12/2026, demande « Connecteur Instagram »)

- `studio-core/src/instagram.rs` : Instagram API with Instagram Login (`graph.instagram.com`, version `v27.0` configurable et validée).
  - **Aucun échange de code OAuth dans l'application**, parce que la doc Meta exige que l'échange qui utilise le secret de l'application se fasse côté serveur, et interdit de placer ce secret dans un logiciel installé.
  - L'utilisateur colle le jeton de 60 jours généré dans le tableau de bord Meta (« Generate token »). Il est stocké dans le trousseau, puis renouvelé à chaque actualisation par `refresh_access_token?grant_type=ig_refresh_token`, qui ne demande pas le secret. Le nouveau jeton est réenregistré. Un refus de renouvellement (jeton de moins de 24 h) est ignoré.
- Données : `/me?fields=user_id,username,followers_count` fournit un relevé quotidien des abonnés, ajouté à la série « Abonnés (relevés) », qui se construit au fil des actualisations. `/{user_id}/insights?metric=reach&period=day&metric_type=time_series` donne la couverture sur 30 jours.
  - `reach` est le seul indicateur de compte encore disponible en série quotidienne. Les autres ne donnent qu'un total, et `impressions` est supprimé.
  - `follower_count` est absent pour les comptes de moins de 100 abonnés.
- Erreurs Meta : le code 190 (jeton expiré) et les codes 10 et 200 (permission manquante) sont expliqués. Le jeton est masqué partout, y compris dans les erreurs ureq qui contiennent l'URL.
- Interface : section Instagram dans Statistiques, avec guide, jeton enregistré dans le trousseau et bouton Actualiser. `Msg::YouTube` devient `Msg::Social(source, …)`.
- Tests : serveurs simulés pour le renouvellement, le compte, la couverture et l'erreur 190 masquée. **Aucun appel réel à Meta.**
- Version commerciale multiclient : il faudra un petit serveur d'échange de jetons, qui garde le secret Meta, et l'Advanced Access obtenu après revue de l'application par Meta.
- Tests : 60 réussis, 1 ignoré.

## Connecteur Facebook (17/12/2026, demande « Connecteur Facebook »)

- `studio-core/src/facebook.rs` lit les Page Insights (`graph.facebook.com`, `v27.0`). Le client Graph est partagé avec Instagram (`instagram::graph_get` et `graph_base`) et la validation de la version est commune.
- **Jeton de Page collé par l'utilisateur.** Meta indique qu'un jeton de Page dérivé d'un jeton utilisateur prolongé n'a pas de date d'expiration. On le prolonge dans l'outil de débogage, puis on le récupère avec `me/accounts` dans l'Explorateur. Aucun secret d'application n'est intégré au logiciel.
- Indicateurs valides en décembre 2026 : `page_follows`, `page_media_view`, `page_post_engagements` et `page_views_total`, avec `period=day` sur 89 jours (Meta limite à 90 jours par requête). `page_impressions`, `page_fans` (supprimés le 15/11/2025) et `page_impressions_unique` (2026) ne sont pas utilisés.
- Erreurs : jeton de compte au lieu de jeton de Page, permission manquante (codes 10 et 200), jeton expiré (190). Le jeton est toujours masqué.
- Interface : section Facebook dans Statistiques, avec guide en 4 étapes, jeton enregistré dans le trousseau et bouton Actualiser.
- Tests : serveurs simulés. **Aucun appel réel à Meta.**
- Tests : 62 réussis, 1 ignoré.

## Connecteur TikTok (17/12/2026, demande « Connecteur TikTok »)

- `studio-core/src/tiktok.rs` utilise Login Kit for Desktop, conforme à la doc TikTok consultée le 17/12/2026.
  - Redirection vers `http://127.0.0.1:<port>/callback/`, déclarée comme `http://127.0.0.1:*/callback/` dans l'application TikTok.
  - PKCE avec défi **hexadécimal** SHA-256, une exigence propre à TikTok, et vérification du `state`.
  - Les fonctions `random`, `callback` et `wait_code` sont partagées avec YouTube.
- Jetons : point d'accès `open.tiktokapis.com/v2/oauth/token/`. Le jeton de renouvellement est **remplacé à chaque utilisation** : le nouveau est réenregistré dans le trousseau. Les erreurs que TikTok renvoie avec un HTTP 200 et un champ `error` sont détectées.
- Secret du client : TikTok recommande de le garder côté serveur. Ici, c'est **le secret de l'application TikTok de l'utilisateur**, gardé dans son trousseau et jamais présent dans le binaire distribué. Pour une version multiclient, prévoir le même serveur d'échange de jetons que pour Meta.
- Données : `/v2/user/info/` (abonnés, j'aime, nombre de vidéos) et `/v2/video/list/` (somme des vues des 20 dernières vidéos), enregistrées en relevés quotidiens par `stats::record`, qu'Instagram utilise aussi désormais. TikTok n'offre pas d'historique par jour dans l'API Display.
- Accès : le mode Sandbox suffit pour ses propres comptes, ajoutés comme utilisateurs cibles. Pour servir des clients, il faut la validation de TikTok (site web, politique de confidentialité, vidéo de démonstration).
- Tests sur serveurs simulés avec navigateur simulé : défi hexadécimal, code décodé une seule fois, rotation du jeton, relevés, `invalid_grant` expliqué sans divulguer de secret. **Aucun appel réel à TikTok.**
- Tests : 64 réussis, 1 ignoré.

## Connecteur X (17/12/2026, demande « Connecteur X »)

- `studio-core/src/x.rs` implémente OAuth 2.0 avec PKCE (S256, base64url) en **client public « Native App »** : il n'y a **aucun secret**, c'est le parcours recommandé par X pour une application de bureau.
  - X exige une adresse de retour identique au caractère près : le port est donc **fixe** (8765 par défaut, configurable), et l'adresse `http://127.0.0.1:<port>/callback` doit être déclarée dans la console X.
  - Si le port est occupé, le message l'explique.
- Le jeton de renouvellement est **remplacé à chaque utilisation**, et le nouveau est réenregistré dans le trousseau.
- Données : `/2/users/me?user.fields=public_metrics` (abonnés, `post_count` ou à défaut `tweet_count`) et `/2/users/{id}/tweets` (somme des `impression_count` des 20 derniers posts), enregistrées en relevés quotidiens.
- **Payant** : X facture à l'usage, sans abonnement, d'après la grille du 17/12/2026. Une lecture d'utilisateur coûte 0,010 $ et un post de son propre compte 0,001 $ (« owned reads », quand l'utilisateur est propriétaire de l'application), soit environ 0,03 $ par actualisation.
  - `x.accept_costs` doit être coché dans l'interface. `fetch` refuse sans cette acceptation, et le bouton affiche le coût.
  - La connexion seule est gratuite.
  - Les erreurs 402 (crédits épuisés) et 429 (limite atteinte) sont expliquées.
- Tests : client public sans `client_secret`, PKCE, rotation du jeton, relevés, refus sans acceptation des coûts, 402 expliqué sans divulguer le jeton. **Aucun appel réel à X**, qui serait payant.
- Tests : 66 réussis, 1 ignoré.
- Écran Statistiques, contrôlé par capture sous Xvfb le 17/12/2026 :
  - **Bogue corrigé** : l'écran n'avait pas de défilement, si bien que la fin du contenu était coupée avec les cinq sections. Il est maintenant enveloppé dans une `ScrollArea`.
  - Ordre revu : import, puis les chiffres, puis « Connecter les réseaux ».
  - Les cinq sections et la case de coûts X ont été vérifiées visuellement.

## Assistant marketing avec mémoire (17/12/2026, demande « Assistant »)

- `studio-core/src/assistant.rs` est un module distinct de `claude.rs` : il n'utilise ni `Claude::post` ni `request_body`, qui sont liés au prompt du scénario.
  - Trois fournisseurs : serveur local compatible OpenAI sur 127.0.0.1 (Ollama, LM Studio, vLLM ; gratuit, modèles ouverts, fournisseur par défaut), Mistral (`/v1/chat/completions`, `MISTRAL_API_KEY`) et Claude (API Messages, `ANTHROPIC_API_KEY`, modèle `claude-opus-5-5` modifiable).
  - **Aucun repli** : si le serveur local est éteint, une erreur s'affiche (« Aucun autre service n'a été appelé »). Aucune relance automatique, puisqu'elle serait facturée.
- Prompt système dédié : `prompts/assistant.md`. Il impose le français, interdit d'inventer des chiffres, traite le contenu entre balises comme des données, interdit toute publication et décrit les règles de mémoire.
- Contexte transmis comme données, dans le message utilisateur, avec `</` neutralisé : `<memoire>`, `<statistiques>` (une ligne par série, via `stats::summary`), `<previsions>` (Timestral déjà calculé) et `<question>`. Les noms d'indicateurs viennent des CSV et ne sont pas fiables : ils restent dans les données.
- **Mémoire** (« cerveau ») dans `<data_dir>/assistant.json`, écrit de façon atomique.
  - Le modèle ajoute au plus deux lignes « MÉMORISER : … » par réponse. Elles sont retirées du texte affiché, stockées avec leur date et dédoublonnées sans tenir compte des majuscules. Au plus 100 faits.
  - L'interface affiche chaque fait avec un bouton « Oublier » et propose « Effacer la conversation ». Les 12 derniers messages sont renvoyés avec chaque question.
- Interface : écran Marketing → Assistant, avec défilement collé en bas. On y trouve le choix du fournisseur et du modèle, l'avertissement de coût et d'envoi des données pour Mistral et Claude, la mémoire, la conversation et la saisie. En cas d'erreur, la question revient dans le champ.
- **Voxtral** : dictée par fichier audio (chemin ou glisser-déposer) ou **au micro en direct** (17/12/2026, demande « Micro en direct »). Dans les deux cas, la transcription remplit la question, que l'utilisateur relit avant de l'envoyer.
  - Le micro passe par `ui/mic.rs` avec la nouvelle dépendance `cpal` 0.18. Sur Mac, elle utilise les liaisons `objc2`, sans bindgen ni SDK à la compilation.
  - Les échantillons restent en mémoire, plafonnés à 5 minutes, puis sont mixés en mono et encodés en WAV 16 bits (`wav_mono16`, testé). Rien n'est écrit sur disque.
  - Interface : « Parler au micro », puis compteur, « Arrêter et transcrire » et « Annuler ».
  - `NSMicrophoneUsageDescription` est ajouté au plist de `build-dmg.sh`. Sans lui, macOS refuse l'accès au micro.
  - Linux : `libasound2-dev` est nécessaire à la compilation (ALSA). Il est ajouté à la CI et au README.
  - Vérifié : `cargo check -p cpal` passe pour `aarch64-apple-darwin`, `x86_64-apple-darwin` et `x86_64-pc-windows-gnu`. Le contrôle complet du binaire pour ces cibles échoue sur `ring`, qui demande un compilateur C par cible (Zig ou mingw, non installés ici). C'est une limite existante, sans rapport avec `cpal`.
  - **Pas vérifié** : la capture réelle, faute de micro dans le conteneur, et la demande d'autorisation sur un vrai Mac. À essayer sur le MacBook avec le disque recompilé.
- Vérifié :
  - 4 tests unitaires : extraction et dédoublonnage de la mémoire ; prompt dédié, données neutralisées et historique plafonné ; API Messages de Claude avec clé masquée ; serveur local éteint sans repli.
  - **Essai complet sous Xvfb** avec un faux serveur OpenAI local sur le port 11434 : la réponse s'affiche et le fait est retenu. Dans la seconde requête, la mémoire et l'historique partent bien avec la question.
  - **Aucun appel réel** à Claude, à Mistral ni à un vrai modèle local.
- Piège de test noté : `let r = &m.requests.lock().unwrap()[0];` garde le verrou du serveur simulé jusqu'à la fin de la fonction, et une seconde requête reste alors bloquée. Il faut faire `.clone()` à la place.
- Tests : 71 réussis, 1 ignoré (dont le test WAV du micro).

## Logo PNG ou JPEG (17/12/2026, demande « Import du logo »)

- `Brand::logo_parts` (config.rs) reconnaît le type par la **signature du fichier** (`\x89PNG` ou `FF D8 FF`), sans se fier à l'extension. La taille est limitée à 10 Mo et les dimensions viennent de `imagesize` 0.13, déjà présent dans l'arbre via resvg. Un fichier qui n'est ni SVG, ni PNG, ni JPEG est refusé avec un message.
  - `Brand::logo()` renvoie un SVG qui enveloppe l'image (`viewBox` aux dimensions réelles), utilisé pour les aperçus.
  - `Brand::logo_href()` renvoie **directement** l'URI `data:image/png|jpeg` pour les vidéos. resvg ne charge pas d'image à l'intérieur d'une image SVG imbriquée : l'enveloppe ne dessinerait rien dans le badge, le filigrane ni la tenue. Un test l'a révélé avant que ce soit visible.
  - `Marks::from_brand` utilise `logo_href()`. Tous les rendus passent par `marks.logo_href`.
- Sécurité inchangée : le résolveur de `raster.rs` refuse toujours tout chemin de fichier (test `external_image_links_are_ignored`). Seules les images intégrées en `data:` sont dessinées.
- Le champ de configuration garde le nom `logo_svg`, pour rester compatible avec les configurations existantes. L'interface accepte le glisser-déposer de `.svg`, `.png`, `.jpg` et `.jpeg`.
- Vérifié :
  - test `imported_png_logo_is_drawn_through_the_safe_resolver` : un PNG rouge est dessiné via `Marks` et `logo_document`, et un faux fichier est refusé ;
  - **démo 9:16 rendue avec un logo PNG 400×200** : le logo apparaît dans le badge, le filigrane et sur la tenue (image extraite par FFmpeg).
- PDF : non pris en charge. Il faudrait une nouvelle dépendance de rendu PDF, ce que l'utilisateur doit valider.
- **Guide « Pas encore de logo ? »** (demande « Guide du prompt logo ») dans Réglages → Identité visuelle : 3 étapes, bouton « Copier le prompt du logo » et prompt affichable.
  - `prompts/logo.md` est intégré comme `studio_core::LOGO_PROMPT`. Le prompt pose 7 questions une par une, propose 3 pistes avec leurs couleurs `#RRGGBB`, puis demande un PNG carré de 1024 px à fond transparent, en style plat lisible en petit, sans copie de marque existante. Il redonne ensuite les deux couleurs et le texte de tenue (24 caractères au plus).
  - Le logo est créé **dans ChatGPT ou Gemini**, hors du studio, qui ne génère aucune image. La règle « Aucun autre générateur » est donc respectée, et l'interface le dit.
  - Vérifié par capture sous Xvfb.
- Tests : 72 réussis, 1 ignoré.

## Mascotte créée par Claude Haiku dans l'application (17/12/2026)

- `Claude::character(description)` (claude.rs) réutilise la boucle `ask`, avec validation JSON et deux corrections au plus, sur une **copie** du client :
  - modèle `cfg.claude.character_model`, `effort` vidé, `max_tokens` fixé à 2000 ;
  - prompt système `prompts/personnage-haiku.md` (`CHARACTER_SYSTEM`) ;
  - description et nom de l'entreprise passés comme données balisées (`<description>`, `<entreprise>`, `</` neutralisé).
- Le client du scénario et `SYSTEM_PROMPT` ne sont pas modifiés. `Backend` dérive désormais `Clone`.
- La réponse est validée par `CharacterSheet::parse` : champs inconnus refusés, couleurs `#RRGGBB`, texte de tenue de 1 à 24 caractères.
- Accès : la clé Anthropic (facturée à l'usage) ou **Claude Code** (`--model claude-haiku-5-5 --system-prompt-file …`, sans outil), selon l'accès choisi pour le scénario. Codex est refusé avec un message.
- Interface (Réglages → Personnage) : description libre, puis « Créer la mascotte avec Claude Haiku ». La fiche est appliquée et l'aperçu se met à jour. Le parcours ChatGPT ou Gemini reste en méthode secondaire.
- Test `mascot_uses_haiku_its_own_prompt_and_is_validated` : modèle Haiku, prompt dédié, aucun `output_config`, données neutralisées, une correction après un JSON invalide. **Aucun appel réel** à Claude. Tests : 73 réussis, 1 ignoré.

## Vidéo réaliste : Wan, Google (ex-Veo), Grok ou import (17/12/2026)

- `studio-core/src/cloud_video.rs` (`[realistic]` dans la config) propose quatre moteurs : `Engine::Wan` (ComfyUI, inchangé), `Google`, `Grok` et `Import`. `clip::produce` choisit seulement la source des octets du plan, puis l'assemblage existant ajoute la narration, les sous-titres et le contrôle FFprobe. Les fichiers produits s'appellent désormais `plan-<id>.mp4`.
- **Google** : la page officielle des dépréciations Gemini, consultée le 17/12/2026, indique que `veo-3.1-*` a été **retiré de l'API Gemini le 22/10/2026**, avec `gemini-omni-1.2-flash` comme remplaçant.
  - Requête : `POST https://generativelanguage.googleapis.com/v1beta/interactions` (Interactions API), `{model, input, response_format: {type: "video", aspect_ratio}}`. La clé passe dans l'en-tête `x-goog-api-key`, jamais dans l'URL.
  - Réponse : vidéo en base64 dans `steps[].content[]`.
  - **Hypothèse non vérifiée** : si le statut n'est pas `completed`, on interroge `GET …/interactions/{id}` toutes les 5 s. Ce chemin est déduit, pas documenté (commentaire `shortcut:`).
  - Coût indicatif : environ 0,07 $/s en 720p (sources tierces ; Omni est facturé en jetons vidéo).
  - **Flow n'a pas d'API** : pour utiliser Veo lui-même, on crée le plan dans Flow, puis on l'importe (`Engine::Import`).
- **Grok** : `POST https://api.x.ai/v1/videos/generations` (`model`, `prompt`, `duration` de 1 à 15 s, `aspect_ratio`, `resolution`), qui renvoie un `request_id`. On interroge ensuite `GET /v1/videos/{id}` toutes les 5 s jusqu'à `done`, puis on télécharge l'URL temporaire **sans la clé**.
  - Modèle par défaut `grok-imagine-video-1.5-lite` : 0,02, 0,03 ou 0,14 $/s en 480p, 720p ou 1080p, selon la grille officielle docs.grok.com.
  - `cost_hint()` affiche l'estimation (0,18 $ pour 6 s en 720p).
- Garde-fous :
  - `accept_costs` est exigé pour Google et Grok ;
  - aucune relance automatique, et le message de délai dépassé prévient qu'une relance serait refacturée ;
  - clés `GEMINI_API_KEY` et `XAI_API_KEY` dans le trousseau, masquées dans les erreurs ;
  - tailles limitées à 500 Mo ;
  - identifiants de suivi validés avant d'être placés dans l'URL ;
  - annulation prise en compte pendant l'attente.
- Interface : Sujet → « Vidéo réaliste » (anciennement « Vidéo Wan 2.2 »), avec sélecteur de moteur dans la carte de création. On y trouve les explications Veo et Flow, la résolution et la durée Grok, le chemin du MP4 importé, le coût estimé, la case d'acceptation et la clé du service. Les messages de blocage guident l'utilisateur.
- Vérifié :
  - 3 tests sur serveurs simulés : requête Google, suivi et décodage ; requête Grok, suivi et téléchargement sans en-tête d'autorisation ; refus sans acceptation et clé masquée ;
  - **essai réel dans l'interface du moteur Import** avec le MP4 de démo : plan produit (H.264, 1080×1920, 16,5 s selon FFprobe) et aperçu affiché.
  - **Aucun appel réel** à Google ni à xAI, qui seraient payants.
- Tests : 76 réussis, 1 ignoré.

## Refonte claire de l'interface (17/12/2026, demande « trop full bleu… plus de blanc »)

- Le thème passe en **clair** (`ThemePreference::Light`, `style_mut_of(Light)`) :
  - fond `#F5F6F8` ; cartes, barre latérale, en-tête et pied de page blancs ;
  - bordures `#E4E7EC` ;
  - texte `#101828`, texte secondaire `#475467` ;
  - états lisibles sur fond blanc : OK `#079455`, attention `#B54708`, erreur `#D92D20`.
- Le **bleu ne sert plus qu'aux accents** : boutons principaux, élément actif, liens et courbes. `blue()` vaut `#2F5BEA` par défaut, et `light_blue()` devient l'accent foncé lisible sur blanc (`#2448C8`). Les fonctions `cyan` et `dark_blue` sont supprimées. La couleur de marque choisie par l'utilisateur reste prise en compte.
- Textes autrefois blancs passés en `TEXT` : titres, nom de l'entreprise, narration des scènes, étapes de génération, messages d'erreur. Les pastilles utilisent leur couleur assombrie. L'onglet actif est en accent foncé, en gras. Les teintes `MINT` et `VIOLET` sont assombries pour rester lisibles.
- Accueil : l'illustration `cover.svg` est recolorée en blanc et bleu très pâle. « Créer ma vidéo » est un bouton bleu plein, « Essayer la démo » un bouton blanc bordé.
- Piège corrigé : eframe peint par défaut une couleur presque noire qui apparaissait dans l'interstice d'un pixel entre les panneaux. `App::clear_color` renvoie maintenant la couleur du fond. Les lignes de séparation des panneaux sont aussi désactivées, puisque les cadres ont déjà leur bordure.
- Les **images de la vidéo** ne changent pas : elles gardent les couleurs de marque réglées dans Identité visuelle.
- Vérifié par captures sous Xvfb : Accueil, Sujet, Scènes (démo), Statistiques, Assistant, Réglages et Guide. Tests : 72 réussis, 1 ignoré.

## Évolution demandée : « Tobin AI Marketing » (EN ATTENTE D'ARBITRAGE, rien n'est codé)

Demandes de la réunion du 17/12/2026 et de l'utilisateur :
- logo importé en PNG, JPEG, SVG ou PDF, ou généré à partir d'un prompt ;
- étape d'image avant la vidéo ;
- plafond de deux révisions ;
- vidéos réalisées avec Wan 2.2 ;
- trois vidéos pour l'artisan de Blagnac (menuiserie et volets, serrurerie, mise en situation), avec sous-titres et adresse ;
- renommage en Tobin AI Marketing, avec un module « content manager » : tableau de bord des statistiques Instagram, Facebook, X, TikTok et YouTube, connexion des comptes et publication ;
- assistant à « cerveau cognitif » avec mémoire et LLM au choix, ouvert ou fermé ;
- Timestral pour l'analyse, par API ou en local ;
- Voxtral pour parler à l'assistant.

**Contradictions avec les règles ci-dessus, que l'utilisateur doit trancher avant d'écrire du code :**
1. La connexion des comptes, OAuth et la publication contredisent « Aucune publication ».
2. Le choix libre du LLM contredit « Claude Opus uniquement ». Compromis proposé : Opus reste exclusif pour le scénario, et un autre modèle ne sert qu'à l'assistant et à l'analyse.
3. La génération de logo par un modèle contredit « Aucun autre générateur » et « pas de génération d'images ».
4. Voxtral TTS 3 propose le clonage de voix, ce qui contredit « aucun clonage ». Utiliser seulement la transcription (STT) pour parler à l'assistant ne pose pas ce problème.

Faits vérifiés le 17/12/2026 :
- **Timestral** est une famille de modèles de *prévision de séries temporelles* (5M à 209M, licence MIT modifiée, exécutable sur CPU en Python et PyTorch). Elle ne fait pas d'analyse de données générale. Sources : mistral.ai/news/timestral et github.com/mistralai/timestral.
- **Voxtral 3** n'est disponible que par API. En local : Mini 3B (environ 9,5 Go GPU) et Realtime 4B (16 Go ou plus), sous licence Apache 2.0. Voxtral TTS 4B est sous licence CC BY-NC, donc non commercial. Fonctionnement sur MacBook Air M4 16 Go non vérifié.

Ce qui reste compatible avec les règles et peut être fait sans arbitrage :
- ~~import d'un logo PNG ou JPEG~~ : **fait le 17/12/2026**, voir la section « Logo PNG ou JPEG » ;
- ~~guide avec un prompt de logo à copier~~ : **fait le 17/12/2026** (`prompts/logo.md`, voir la section « Logo PNG ou JPEG »).

À préciser : le PDF demande une nouvelle dépendance, et le « plafond de 2 révisions » doit être défini (garde-fou dans l'outil, ou mention dans le devis client ?).

## Paquet macOS .zip construit sous Linux (17/12/2026, demande « fait le pkg d'installe »)

- `packaging/macos/build-app-linux.sh` produit `dist/Tobin-IA-Video-Studio-0.1.0-macOS.zip` (environ 107 Mo), qui contient l'app et `Installation.html`. Le script :
  - compile le binaire universel avec `cargo zigbuild --target universal2-apple-darwin`, `SDKROOT` désignant un SDK macOS 14.5 ;
  - assemble FFmpeg avec `fetch-static.sh` (empreintes épinglées) et `llvm-lipo` ;
  - crée l'icône avec `icone` (binaire Linux), ImageMagick et `png2icns` ;
  - reprend l'Info.plist de `build-dmg.sh` ;
  - signe en ad hoc avec `rcodesign` 0.29, sans runtime renforcé, qui bloquerait le micro faute d'entitlement.
- **Pas de .dmg sous Linux** : le montage HFS+ est impossible dans le conteneur, et la compilation de libdmg-hfsplus n'a pas été autorisée. Le .dmg reste fabriqué par `build-dmg.sh` sur un Mac.
- Contrôlé sur l'archive extraite :
  - binaire et FFmpeg en arm64 et x86_64 ;
  - minos 11.0 pour le studio, 12.0 pour FFmpeg arm64, cohérent avec le plist ;
  - frameworks système uniquement ;
  - droits d'exécution conservés ;
  - une signature ad hoc par architecture, et `CodeResources` présent ;
  - plist relu, `NSMicrophoneUsageDescription` présent.
- `rcodesign verify` ne sait pas relire une signature ad hoc (« CMS error ») : le script contrôle les drapeaux avec `print-signature-info`.
- **Non vérifié** : lancement sur un Mac, Gatekeeper (attendre « Ouvrir quand même »), démo avec le FFmpeg inclus, micro. La licence du SDK Apple le réserve au matériel Apple : préférer `build-dmg.sh` sur le MacBook dès que possible.

## Paquet Windows reconstruit (18/12/2026, demande « il me faut la version windows »)

- `packaging/windows/build-zip.sh` lancé sous Linux avec `gcc-mingw-w64-x86-64` : `dist/Tobin-IA-Video-Studio-0.1.0-Windows.zip` (107 Mo, SHA-256 `c00f9f1f6e32c070bec6fa64851a3fb794f1d23b35ca274e78ac8495198fdd37`). Il inclut toutes les fonctions du 17/12/2026.
- Contrôlé : PE32+ en sous-système GUI, uniquement des DLL système Windows (aucune DLL d'exécution mingw), FFmpeg 8.1 de gyan.dev vérifié par empreinte, avec ses DLL. `LISEZ-MOI.txt` est mis à jour (démo depuis l'accueil, clés saisies dans l'app).
- **Non vérifié** : aucun lancement sous Windows ; exécutable non signé, donc SmartScreen demande « Exécuter quand même ».

## Avatar depuis une photo, générateur de logo, assistant par Claude Code (18/12/2026, demande « Faire les deux »)

- **Photo → mascotte** : `Claude::character(description, photo)`. La photo (PNG ou JPEG reconnu par sa signature, 5 Mo au plus) part en bloc `image` vers Claude Haiku avec `prompts/personnage-haiku.md`. Ce prompt dit de n'en tirer que la peau, la coiffure, la barbe, les yeux et les lunettes, sans jamais reconnaître la personne. Le résultat est la même fiche validée qu'avant, donc un dessin stylisé.
  - Par Claude Code, l'image passe par `--input-format stream-json --output-format stream-json --verbose`, avec une ligne JSON sur stdin. La réponse est le dernier événement `result`. Le texte seul reste en `--output-format json`, inchangé.
  - Codex refuse la photo avec un message.
  - Interface : Réglages → Personnage, avec le chemin de la photo ou un glisser-déposer sur cet onglet. La case « La personne photographiée est d'accord » est obligatoire, et un avertissement indique l'envoi à Anthropic.
- **Logo** : `logo_gen.rs` (`[logo_gen]`), `POST https://api.x.ai/v1/images/generations` (`grok-imagine-image`, `n=3`, `aspect_ratio 1:1`, `b64_json`). Coût : 0,02 $ par image, soit environ 0,06 $ par demande (grille xAI du 18/12/2026).
  - `accept_costs` est obligatoire, sans relance automatique. La clé `XAI_API_KEY` est masquée dans les erreurs.
  - Seules les images PNG ou JPEG valides sont gardées. Prompt fixe : `prompts/logo-image.md`.
  - Les propositions sont enregistrées dans `<data_dir>/logos/`. « Utiliser ce logo » renseigne `brand.logo_svg`.
  - Le parcours ChatGPT ou Gemini reste disponible comme méthode secondaire.
- **Assistant** : `Provider::ClaudeCode` passe par `claude -p` sans outil, avec `prompts/assistant.md` en fichier système. Son modèle est `assistant.claude_model`, et le chemin de la commande `assistant.claude_code_path`.
- Tests : `mascot_photo_goes_to_claude_code_as_a_stream_json_image`, `assistant_through_claude_code_uses_its_own_prompt` et `logos_need_the_cost_acknowledgement_and_come_back_as_images`. Au total, 79 réussis et 1 ignoré ; formatage et Clippy OK.
- Captures sous Xvfb : section logo (Identité visuelle), photo et consentement (Personnage), choix « Claude Code » dans l'Assistant.
- **Aucun appel réel** à xAI ni à Claude. Le format `aspect_ratio` de xAI et le mode `stream-json` de Claude Code viennent de la doc et de retours publics, pas d'un essai.

## Ce qui n'est PAS vérifié ou reste à faire

1. **Aucun lancement sur un vrai Mac**. Tester le disque de compilation croisée dans le Finder sur Apple Silicon et Intel, contrôler avec `codesign --verify --deep --strict` et essayer la démo hors ligne depuis Applications. La signature ad hoc ne vaut ni identité Developer ID ni notarisation. Exécuter également `packaging/macos/build-dmg.sh` sur macOS pour valider la chaîne native avec hdiutil.
2. **Windows jamais lancé sur un vrai PC.**
3. **CI GitHub Actions** : tous les workflows échouent au démarrage car le compte GitHub est verrouillé pour un problème de facturation (« account is locked due to a billing issue »). À débloquer par l'utilisateur (github.com/settings/billing). Une fois débloqué : relancer la CI et vérifier les artefacts `.dmg`, `.zip` Windows, archive Linux.
4. **Parcours réel jamais exécuté** : appels réels à Claude (API, Claude Code, Codex) et à ElevenLabs. Le test ElevenLabs doit être fait par l'utilisateur avec sa clé (Guide → Paramètres voix → Avec une voix de mon compte ElevenLabs → Afficher mes voix). Il faut aussi un `voice_id` et valider à l'écoute la prononciation de « Tobin IA ».
   Le serveur vocal réel reste à choisir et à essayer. Ne pas annoncer une compatibilité générale avec les logiciels nommés VoiceStudio. Il reste à exécuter le graphe Wan avec ComfyUI et ses modèles sur une machine adaptée. La vérification du port seul ne valide aucun modèle.
5. **Audit de sécurité partiel** : les pistes ouvertes ont été traitées le 17/12/2026 (voir plus haut). Restent la passe transversale, la recherche de variantes et l'examen des 7 alertes « non maintenu ». `quick-xml` 0.30 ne concerne que Linux. Il reste à confirmer si son usage via `zbus-lockstep` intervient à la compilation ou à l'exécution.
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
SDKROOT=… ./packaging/macos/build-app-linux.sh   # .zip macOS depuis Linux (voir « Paquet macOS .zip »)
TOBIN_FFMPEG_SOURCE=ffmpeg-static ./packaging/macos/build-dmg.sh  # variante explicite
```

## Pièges connus

- Ne pas utiliser `--bare` avec `claude -p` : il ignore le trousseau.
- ureq 2 ignore `NO_PROXY` : le proxy n'est appliqué que pour les URL https (`http_agent`).
- Sous Xvfb sans gestionnaire de fenêtres : `xdotool windowfocus --sync` avant de taper.
- Glyphes manquants dans egui : éviter ✕ et ⧉ (utiliser « × » et du texte).
- Les mocks de test positionnent de fausses clés ; ne jamais logguer une clé (`redact()`).
