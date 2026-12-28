# Audit de Pier

Ce rapport couvre l'état du dépôt au 20 décembre 2026, modifications non commitées comprises.

Six agents ont lu le code : sécurité (deux), performance (deux), qualité du code, finitions de l'interface. J'ai vérifié chaque constat corrigé en relisant le code, puis par un test ou une capture. Les constats encore ouverts gardent une étiquette :
- **vérifié** : relu dans le code par moi ;
- **signalé** : relevé par un agent avec citation du code, pas relu ligne à ligne par moi.

Les numéros de ligne sont ceux d'avant les correctifs pour les points corrigés, ceux d'aujourd'hui pour les autres.

Domaines : **A** sécurité, **B** performance, **C** qualité du code et bugs, **D** finitions de l'interface.

---

## 1. Mesures

Le test `frame_cost` (`src/app/preview.rs`) mesure le temps CPU pour construire une image hors écran, en release, fenêtre de 1 600 × 1 000. Il simule 400 images avec la molette rapide, en rafales haut et bas. Le cas « redimensionnement » simule un bord de fenêtre tiré de 4 points par image. Le budget à 240 Hz est de 4,2 ms par image.

Commande : `cargo test --release --bin pier frame_cost -- --ignored --nocapture`

| Cas | Avant (médiane / p95 / max) | Après (médiane / p95 / max) |
|---|---|---|
| Conversation courte | 2,13 / 2,77 / 3,35 ms | 0,62 / 0,71 / 1,22 ms |
| 2 000 messages | 7,45 / 8,92 / 10,47 ms | 1,01 / 1,17 / 1,38 ms |
| 10 onglets, 3 volets | 3,24 / 3,81 / 4,59 ms | 1,26 / 1,47 / 1,65 ms |
| Redimensionnement, 2 000 messages | 1,71 / 1,91 / 2,07 ms ¹ | 1,45 / 1,62 / 1,88 ms |

¹ Mesuré après les autres correctifs, en remettant seulement l'ancien comportement des hauteurs. Ce chiffre isole donc ce seul correctif.

Ce que la mesure ne voit pas : le temps GPU, la présentation à l'écran et DirectWrite. Le vrai test reste `PIER_FRAMES=1` dans l'application (fichier `%LOCALAPPDATA%\Pier\frames.csv`). Je ne l'ai pas lancé, car il faut ouvrir une fenêtre sur ton écran.

---

## 2. Constats critiques

### A1. « Always allow » propose `git grep`, et `git grep -O<programme>` lance n'importe quel programme. Corrigé.
- **Où :** `extension/pier-approvals.ts:257`, dans `SUBCOMMANDS.git`. Aucun motif de `RISKS` ne couvrait ce cas.
- **Le problème :** git lance `<programme> fichier…` sur chaque fichier trouvé. Une fois « git grep » dans la liste, la commande passe sans rien demander.
- **Scénario :** l'utilisateur autorise une fois un `git grep foo` anodin. Plus tard, une injection de prompt fait lancer `git grep -Orm -e .` : les fichiers trouvés sont supprimés, sans question. L'agent l'a vérifié avec git 2.56.1 et l'extension.
- **Correctif :**
  - `grep` est retiré des propositions.
  - Un nouveau risque, « runs a program its arguments name », fait toujours demander, même pour une entrée déjà dans la liste. Il couvre `-O`, `-iO`, `--op…`, `-toolexec`, `-vettool`, `-exec`, `-execdir`, `--script-shell` et `--config`.
  - 13 vérifications ont été ajoutées dans `check.mjs`.
- **Coût :** S.

### B1. Le fond dégradé était refait à chaque image. Corrigé.
- **Où :** `src/app/style.rs`, `paint_background`. Le dégradé Aurora avec dérive est actif par défaut.
- **Le problème :** à chaque image, Pier refaisait 16 641 sommets avec des sinus, 32 768 triangles et le tramage.
- **Scénario :** environ 0,5 à 1 ms de CPU par image de défilement, rien que pour le fond.
- **Correctif :** le maillage est gardé dans `ctx.data` avec une clé : zone, temps arrondi au dixième de seconde, part, ppp, couleurs du thème et réglages du dégradé. Il n'est refait qu'au changement, au plus 10 fois par seconde pendant la dérive. Le commentaire existant disait déjà qu'un dixième de seconde reste sous le pixel.
- **Coût :** S.

### B2. Chaque appel d'outil était relu en JSON plusieurs fois par image. Corrigé.
- **Où :**
  - `src/session/transcript/mod.rs`, `runs()` ;
  - `src/app/transcript_view.rs`, `run_end`, calculé pour chaque run à chaque image (O(R²)) ;
  - `src/app/info.rs`, `touched()`, appelé 2 à 4 fois par image, qui clonait en plus tous les diffs ;
  - `src/app/files_view.rs`, `pi_diffs`.
- **Scénario :** 2 000 messages coûtaient 7,45 ms par image, soit au-delà du budget de 240 Hz.
- **Correctif :**
  - `tool_name()` lit le nom sans parser.
  - `Entry.target` garde la cible lue une fois, quand l'appel est complet.
  - La fin de run n'est calculée que pour les réponses dessinées.
  - Les diffs sont empruntés (`&str`) au lieu d'être clonés.
  - Deux tests ont été ajoutés.
- **Coût :** M.

### C1. Une espace insécable dans le message faisait paniquer Pier à chaque image. Corrigé.
- **Où :** `src/complete.rs:34-35` et `:45-47`. `rfind(char::is_whitespace) + 1` coupe au milieu d'un caractère de 2 ou 3 octets.
- **Scénario :** en français, on tape `Corrige ceci :`, où l'espace avant les deux-points est insécable. La recherche de mention `@` panique, à chaque image.
- **Correctif :** `last_word()` avance de la vraie longueur du caractère. Quatre cas ont été ajoutés au test.
- **Coût :** XS.

### D1. Le focus clavier était invisible sur presque tous les contrôles peints à la main. Corrigé en partie.
- **Où :** `style.rs`, `icon_button_in`, `switch` et `segmented` ; lignes de la barre latérale ; onglets ; arbre de fichiers ; onglets et boutons de l'inspecteur.
- **Le problème :** aucun de ces contrôles ne testait `has_focus()`.
- **Scénario :** au clavier, Tab avance, mais on ne voit pas où l'on est.
- **Correctif :** `style::focus_ring` trace un trait de 1,5 px, lisible à 4,5:1 sur le fond. J'ai vérifié dans egui 0.37 que la souris ne donne pas le focus à ces widgets : rien ne change au clic.
- **Reste à faire :** cartes d'add-ons, galeries de thèmes, pastilles de couleur, lignes de `new_page`, lignes de projets.
- **Coût :** M (fait pour l'essentiel).

---

## 3. Constats importants

### Sécurité (A)

| # | Où | Problème et scénario | Correctif et coût | Statut |
|---|---|---|---|---|
| A2 | `src/app/markdown.rs`, `file_named` | `path.is_file()` passait avant le contrôle « dans le dossier ». Un `` `\\hote\partage\x` `` écrit par le modèle faisait toucher le réseau par Windows, ce qui peut envoyer l'empreinte NTLM, rien qu'en affichant la réponse, puis de nouveau toutes les 2 s. | `inside()` d'abord : il lit le nom avant le disque. Test sur `\\…` et `//…`. XS | Corrigé, vérifié |
| A3 | `src/git.rs:60`, `git()` | Le git de Pier, lancé par la puce de branche sur tout dossier ouvert, n'avait pas les protections données à Pi. Un dossier monté en dépôt « bare » avec `core.fsmonitor=./x.sh` exécute son script. Vérifié par l'agent. | `git_hardening_env` appliqué aussi à Pier (`safe.bareRepository=explicit`, `core.fsmonitor=false`). Test : un dépôt bare est refusé. XS | Corrigé, vérifié |
| A4 | `src/app/info.rs`, colonne « Waiting for you » | On pouvait autoriser avec ✓ sans voir la commande ni les risques. Quand une ligne disparaissait, la suivante glissait sous le pointeur et restait cliquable tout de suite. | La première ligne de la commande est affichée. ✓ n'est actif que si tout tient sur une ligne courte, sans risque, sans cible hors du dossier et sans outil non contrôlé ; sinon l'infobulle dit d'ouvrir la conversation. Toute la colonne attend de nouveau 400 ms quand ses lignes changent. S | Corrigé, vérifié. **Changement d'habitude possible, voir § 7** |
| A5 | `extension/pier-approvals.ts`, `outsideTargets` | Le `cwd` d'un agent est choisi par le modèle et déplace la limite « dans le dossier ». La carte affichait « Folder not checked ». | Un `cwd` hors du dossier, en mode simple, parallèle ou chaîne, s'affiche maintenant en rouge sur la carte. 4 vérifications. S | Corrigé |
| A5b | `extension/pier-agents.ts:465` | Le mode n'est transmis à un agent qu'à son lancement. Repasser la conversation en Plan ne bride pas un agent déjà parti en Accept edits. | Transmettre le mode à chaque changement, ou couper les agents au changement. M | Reste (signalé) |
| A6 | `src/session/agents.rs`, `worktree()` | Les infos de worktree lues dans un résultat d'outil étaient passées telles quelles à `git branch -D` et `worktree remove --force`. Une session modifiée pouvait faire supprimer la branche `release`. | Seules les branches `pier/…`, une base hexadécimale et un chemin sous `pier\worktrees` sont acceptés. Test. XS | Corrigé |
| A7 | `src/app/addons_page.rs:817/854/916`, `src/addons.rs:604` | Les secrets MCP d'un projet sont écrits en clair dans `.pi/mcp.json`, souvent versionné. | Les écrire dans le `mcp.json` de l'utilisateur, ou prévenir. S | Reste (signalé) |
| A8 | `src/app/browser.rs:510` | Le filtre « pas de réseau local » se fie au nom. `nas.local.`, avec un point final, ou `nip.io` passent, et seule la navigation de premier niveau est filtrée. | Normaliser le nom (point final), résoudre l'adresse et tester la plage IP. M | Reste (signalé) |

### Performance (B)

| # | Où | Problème et scénario | Correctif et coût | Statut |
|---|---|---|---|---|
| B3 | `src/diag.rs`, `pi_event` | Au niveau normal, chaque ligne `message_update` (un jeton) était parsée en entier. Ce coût croît en O(n²) sur une longue réponse. | Les mises à jour sont ignorées avant le parse (`protocol::is_update`), et la trame n'est découpée qu'une fois (`process.rs`). XS | Corrigé |
| B4 | `src/app/style.rs`, `Theme::settled` | Le thème était recalculé (environ 70 `powf`) à chacun des 200 à 400 appels par image. | Mémorisé par fil, avec une clé sur les 5 réglages qui le déterminent. XS | Corrigé |
| B5 | `src/app/style.rs`, `show_tip` | Les 75 `.tip()` calculaient thème, cadre et texte à chaque image, même invisibles. | Sortie immédiate si le pointeur n'est pas sur le widget et que son infobulle n'est pas ouverte (même règle qu'egui). XS | Corrigé |
| B6 | `src/app/settings_page.rs:466` | Les deux lignes « When Pi finishes » partageaient un id. Une recherche qui les montre ensemble faisait redessiner à chaque image, donc à 240 Hz. | Id par page et par titre. XS | Corrigé |
| B7 | `src/app/composer.rs`, `run_line` | Pendant une approbation, l'état Blocked compte comme « en cours » : le spinner faisait redessiner à 240 Hz tout le temps de l'attente. | Point jaune fixe pendant l'attente, comme dans l'onglet et le rail. XS | Corrigé |
| B8 | `src/app/transcript_view.rs`, `Heights` | Toute la mémoire des hauteurs était jetée à chaque image de redimensionnement, puis tout le texte réestimé. | Les hauteurs mesurées restent comme estimation jusqu'au prochain dessin de chaque ligne. 1,71 → 1,45 ms. XS | Corrigé |
| B9 | `files_view.rs`, `tree` ; `review.rs`, `diff_line` | L'arbre de fichiers et la page Changes peignaient toutes les lignes, même hors écran (`node_modules` déplié, 2 000 lignes). | `is_rect_visible` avant de peindre. XS | Corrigé |
| B10 | `src/git.rs:60` | Le `git status` de la puce, lancé toutes les 4 s, prenait `index.lock` : un `git add` de Pi pouvait échouer. | `GIT_OPTIONAL_LOCKS=0`. XS | Corrigé |
| B11 | `style.rs`, `fade_scrolled` / `cut_at` | Retessellation CPU, 4 copies du maillage et un `Vec` par triangle près des bords. 1 à 3 ms avec un gros fichier ouvert. | Un masque au lieu du `Vec`, sauter les maillages qui ne touchent pas la ligne. S | Reste (signalé) |
| B12 | `files_view.rs:719/827/868` ; `:724` ; `:689-713` | L'arbre est cloné à chaque image. Les dossiers ouverts sont relus en synchrone toutes les 2 s. « Find a file » parcourt jusqu'à 20 000 entrées à chaque frappe. | Arbre en place ou dans un `Arc` ; relecture et recherche dans un fil. S à M | Reste (signalé) |
| B13 | `projects_page.rs:82/88` ; `diagnostics_page.rs:84` ; `health_page.rs:147` | 6 à 7 `stat` par projet et par image. Les 3 000 lignes de diagnostic sont copiées sous mutex à chaque image. | Calcul à l'ouverture de la page, ou quand le compte change. S | Reste (signalé) |
| B14 | `updates_page.rs:15` → `updates.rs:254` ; `settings_page.rs:1087` ; `accounts_page.rs:344` | Fichiers relus et PATH parcouru à chaque image sur les pages Réglages. | Cache horodaté. S | Reste (signalé) |
| B15 | `style.rs`, `faded` | Copie profonde du galley de chaque titre tronqué, à chaque image. | Cache avec pour clé (Arc source, largeur). S | Reste (signalé) |
| B16 | `sidebar.rs:702-898`, `:944` ; `projects.rs:165` | « Show all » dessine 200 lignes. `exists()` est appelé par épingle et par image. Le tri recalcule sa clé à chaque comparaison. | Visibilité avant de formater, cache de `missing`, `sort_by_cached_key`. S | Reste (signalé) |
| B17 | `window.rs:285/290` (fenêtre transparente seulement) | `sleep` dans `logic()` avant l'entrée, et `EnumDisplaySettingsW` chaque seconde. | Redemander la fréquence au seul changement d'écran ; attendre la vblank. S à M | Reste (signalé, à mesurer avec PIER_FRAMES) |
| B18 | `markdown.rs:330` | Chaque réponse visible est reparsée à chaque image. | Cache des blocs par (texte, largeur). M | Reste (signalé) |
| B19 | `tab/mod.rs:143` → `sessions.rs:147` ; `checkpoint.rs:206` ; `recent.rs:33` | Lecture du JSONL entier au clic. `metadata` est appelé sur chaque fichier au-delà de `MAX_FILES`. `is_dir()` sur un NAS absent au démarrage. | Passer les infos déjà connues ; `break` ; ne plus filtrer au chargement. S | Reste (signalé) |

### Qualité du code et bugs (C)

| # | Où | Problème et scénario | Correctif et coût | Statut |
|---|---|---|---|---|
| C2 | `src/settings.rs`, `load` | Un `settings.json` cassé, ou enregistré avec BOM par PowerShell 5.1 ou le Bloc-notes, donnait les réglages par défaut. Ceux-ci étaient réécrits à la première sauvegarde : les réglages de l'utilisateur étaient perdus. | Le BOM est accepté (aussi dans `presets.rs`, `allowlist.rs` et l'extension). Un fichier illisible est d'abord copié en `settings.invalid.json`, et le message le dit. Test. S | Corrigé |
| C3 | `src/updates.rs`, `git()` | La vérification des mises à jour lançait git sans `GIT_TERMINAL_PROMPT=0` : une demande d'identifiants pouvait bloquer en arrière-plan. | Elle passe par `crate::git::git`, qui a aussi les protections de A3. XS | Corrigé |
| C4 | `tab/mod.rs`, `stop` | Stop rendait le texte d'un message en attente, mais perdait ses images. | Les images reviennent avec le texte. Test. XS | Corrigé |
| C5 | `tab/mod.rs`, `attach_later` | Une image dont la préparation panique laissait le compteur bloqué. Tout envoi était refusé et la fenêtre redessinait sans fin. | `catch_unwind` : l'image est refusée avec un message. Test. XS | Corrigé |
| C6 | `src/projects.rs:247-255` | Les erreurs d'écriture sont avalées, et deux fenêtres s'écrasent mutuellement. | Signaler l'erreur ; relire et fusionner avant d'écrire. S | Reste (signalé) |
| C7 | `src/files.rs:8-12`, `write_atomic` | Pas de `sync_all`. Nom temporaire prévisible par processus : deux fils peuvent écrire le même. | `sync_all`, et un nom avec compteur. S | Reste (signalé) |

---

## 4. Constats mineurs

**A, sécurité** (tous restent ouverts, signalés) :
- `src/app/mod.rs:55-63` : « Open with the system's app » sur un `.bat`, `.cmd`, `.js` ou `.lnk` écrit par Pi l'exécute.
- `src/git.rs:307` : `host.starts_with("github.")` prend `github.evil.example` pour GitHub.
- `extension/pier-approvals.ts:475` : l'hôte de `pier_connect` est choisi par le modèle (hameçonnage, sans injection d'arguments).
- `pier-approvals.ts:557` : `read` lit `~/.pi/agent/auth.json` et `~/.ssh` sans demander. C'est voulu (README).
- `src/diag.rs:293-311` : le masquage s'arrête à un `\` échappé, et le niveau Everything journalise les événements bruts.
- `journal.rs:32` : les commandes ne sont pas masquées et jamais purgées.
- `pi/models.rs:144` : la découverte de modèles envoie la clé en http à tout hôte.
- `addons.rs:445` : curl sans `--proto =https`.
- `updates.rs:321` : `git pull` et build sans vérification.
- `browser.rs:28` : le relais local n'a pas de jeton.
- `updates.rs:340` : un `’` dans un chemin casse le script de redémarrage.
- go et cargo avec une entrée build/test dans la liste : en Accept edits, le code écrit par le modèle s'exécute sans demander. C'est assumé dans un commentaire de l'extension, mais le README ne le dit pas.

**B, performance** (restent ouverts, signalés) :
- Menus longs mis en page avant le test de visibilité (`menu.rs:258`).
- DirectWrite : un `PathBuf` est cloné et haché par glyphe (`dwrite.rs:112`).
- `browser.rs:290/306` : bornes et visibilité réappliquées à chaque image.
- `mod.rs:736` : `dirty()` compare le tampon au disque à chaque image.
- `search.rs:76` : tout le texte est mis en minuscules à chaque jeton.
- `complete.rs:16` : `to_lowercase` sur 20 000 chemins par frappe `@`.
- Spinner : `points.clone()` inutile.
- Images en base64 gardées à vie.

**C, qualité** :
- Corrigé : saut de page dans un commentaire (`%LOCALAPPDATA%\Pier` suivi de `rames.csv`) ; vrai retour à la ligne dans `log.join` ; deux commentaires de doc orphelins ; `days * 24 * 3600` sans borne (`diag.rs`, `mod.rs`), passé en `saturating_mul`.
- Reste :
  - d'autres retours à la ligne littéraux (`info.rs:613`, `status_bar.rs:182/209`, `transcript_view.rs:959`), justes mais peu lisibles ;
  - des docs mal placées (`process.rs:32`, `sessions.rs:139`, `transcript/mod.rs:781`, `style.rs` « A state as a chip » au-dessus de `faded`) ;
  - des doublons : `%APPDATA%\pier` ×9, `CREATE_NO_WINDOW` ×10, `open_link` ×3, tailles en base 1024 contre 1000 ;
  - `diff::unified` en LCS pèse environ 36 Mo pour 3 000 lignes.

**D, interface** (tous vérifiés en lecture par l'agent ; le n° 1 est aussi vu en capture) :
1. **Corrigé :** Retry et « Error 429 » sortaient de la carte d'erreur à 150 % en fenêtre étroite (`transcript_view.rs`, `error`). Captures avant et après en § 6.
2. **Corrigé :** contraste des états. Le vert, le rouge et le jaune utilisés comme texte n'atteignaient pas 4,5:1 dans 11 à 19 thèmes sur 36 (pire cas : jaune d'Ayu clair à 1,75:1). Ils passent par `readable()`, qui les fonce (ou les éclaircit sur fond sombre) en gardant leur teinte : un premier essai qui les rapprochait de la couleur du texte rendait le jaune gris dans Ayu clair, et je l'ai retiré. Le texte des boutons principaux (`primary_fg`) aussi, et le texte des boutons rouges prend blanc ou noir selon le contraste. Le test `every_look_reads_at_aa` couvre maintenant ces paires.
3. **Corrigé :** une notice de succès avait la même icône d'alerte qu'une erreur ; elle prend ✓.
4. **Corrigé :** la fermeture de la visionneuse et le × des lignes de la barre latérale n'avaient pas de nom pour les lecteurs d'écran. Ils en ont un, plus une infobulle pour la visionneuse.
5. **Reste :** la couleur d'accent comme texte échoue dans 10 thèmes. Il faudrait un `accent_text`, mais toucher l'accent lui-même changerait le design.
6. **Reste :** alphas 0,6 et 0,7 sur du texte (touches d'approbation `approvals.rs:186`, numéros de ligne `files_view.rs:554/565`, gouttière `review.rs:430`) : de 2 à 3:1.
7. **Reste :** le point d'état d'une tête de volet ne dit l'état que par la couleur, et le volet actif est toujours en accent (`panes.rs:921`). Running est presque invisible (1,3 à 2,3:1).
8. **Reste :** lignes de réglages sans largeur réservée pour les contrôles (`updates_page.rs`, `accounts_page.rs`, `health_page.rs`). À 150 % en fenêtre étroite, les boutons peuvent déborder. Modèle à suivre : `settings_page.rs`, la ligne avec `set_width(room)`.
9. **Reste :** `.strong()` ne met pas en gras dans Pier, il ne change que la couleur, déjà `fg`. Concerné : `accounts:312`, `addons:687`, `agents_view:64/347`, `diff_view:24`, `health:165`, `info:293`. Je n'ai pas changé ces endroits : passer en semi-gras changerait leur aspect.
10. **Reste :**
    - deux systèmes d'infobulles (`.on_hover_text` à 30 endroits, contre `.tip()`) ;
    - cinq styles d'état vide ;
    - quatre façons d'afficher une erreur ;
    - quatre styles de bouton destructif ;
    - `ui.spinner()` d'egui dans `updates_page.rs:174` ;
    - libellés non tronqués (`files_view:384`, `projects_page:65-104/499`, `review:345`, `roles:187`) ;
    - hauteurs mêlées (26, 28 et 32) dans la barre de fichier et entre la liste déroulante et les boutons.

---

## 5. Échelles d'espacement et de typographie

Les échelles sont posées dans `src/app/style.rs` (`style::space`, `style::text`, `style::CONTROL_H`). Elles alimentent `apply()` sans changer aucune valeur.

| Espacement | XXS | XS | S | M | L | XL | XXL | XXXL |
|---|---|---|---|---|---|---|---|---|
| points | 2 | 4 | 6 | 8 | 12 | 16 | 24 | 32 |

| Texte | MICRO | SMALL | CODE | BODY | LARGE | TITLE |
|---|---|---|---|---|---|---|
| points (avant la taille de texte) | 11 | 12 | 13 | 14 | 16 | 20 |

Hauteur d'un contrôle : `CONTROL_H = 28`.

Déjà migrés, à valeur égale : les styles de texte et les espacements d'`apply()`, les touches des menus et des infobulles (MICRO), le champ de la palette (LARGE), les marges de la carte d'approbation (XXL) et de la page Réglages (XXXL).

À migrer. Chaque migration change un peu le rendu : je propose de la faire écran par écran, avec captures avant et après.

- **`add_space(10.0)` ×20** (vers L entre blocs, M dans un bloc) : `accounts_page:232,234` · `addons_page:717` · `catalog:108` · `info:104` · `new_page:198,368` · `palette:169,185,187,237,240` · `projects_page:246,279,308,553,556` · `review:384` · `settings_page:256` · `status_bar:532`.
- **`add_space(14.0)` ×8** (vers L ou XL) : `diagnostics_page:38` · `health_page:177` · `new_page:378` · `palette:233,244` · `settings_page:114` · `transcript_view:913` · `updates_page:44`.
- **`add_space(18/20/22)`** (vers XL ou XXL) : `agents_view:341,353,436` · `health_page:213` · `projects_page:199,203` · `roles:225,233` · `transcript_view:460`.
- **Valeurs isolées 7, 30 et 40** : `addons_page:439` · `files_view:477` · `info:189`.
- **Marges hors échelle :**
  - (14,10) : `files_view:488,497`, `transcript_view:1126` ;
  - (12,10) : `addons:758`, `projects:481` ;
  - (10,6) : `search:112`, `style` (infobulle) ;
  - (10,8) : `approvals:121` ;
  - (12,5) : `browser:588` ;
  - (9,4) : `review:162` ;
  - (12,14) : `settings:83` ;
  - (0,5) : `style` ;
  - (16,10) : `transcript_view:932` ;
  - `inner_margin(20)` des 4 dialogues : `mod:100,747,803`, `sidebar:444`.
- **Tailles de texte hors échelle :**
  - 13 : `panes:433`, `settings_page:305,422` ;
  - 11,5 : `diagnostics:88` ;
  - 9 : `review:55` ;
  - 15 en gras : `projects:255` ;
  - corps × 1,3 : `transcript_view:92` ;
  - `size(20)` : `accounts:312`, `health:318` (vers TITLE).
- **Hauteurs :** lignes de 24, 26, 30, 34, 48, 52, 56 et 60 points ; liste déroulante de 32 et Save de 26, contre 28 pour les contrôles.

---

## 6. Lots réalisés

Toutes les vérifications de la section 2 ont été lancées avant de commencer et après les lots. Le résultat final est en § 8.

1. **Sécurité critique :** A1, A2, A3, A4, A5, A6, C3.
2. **Bugs :** C1, C2, C4, C5, plus les caractères de contrôle et les docs orphelines.
3. **Performance :** B1 à B10.
4. **Finitions de l'interface :** D1 (anneau de focus), D2 (contraste), carte d'erreur, notice de succès, noms accessibles, échelles en constantes.

Captures :
- `target/ui-preview/*.png`, générées par `cargo test --bin pier preview -- --ignored` ;
- un nouvel écran `error-card` et `error-card-narrow-150` ;
- avant le correctif de la carte d'erreur : `%TEMP%\claude\s\626621739471\scratchpad\before-ui\` ;
- avant tout changement : `…\scratchpad\before\`.

---

## 7. Risques et changements visibles

- **Colonne « Waiting for you » :** ✓ est désactivé pour une commande longue, à risque, hors du dossier, ou pour un outil non contrôlé. Il faut alors ouvrir la conversation. Si tu utilisais ✓ là pour tout, c'est un changement d'habitude. Il se retire en une ligne (`plain` dans `info.rs`).
- **Couleurs d'état :** dans certains thèmes clairs (Ayu, Everforest, Rosé Pine, Catppuccin), le vert, le rouge et le jaune sont plus foncés. Ils gardent leur teinte : le jaune devient ambré. Vérifié sur la capture d'Ayu clair. Le texte des boutons principaux peut passer du blanc au noir dans quelques thèmes sombres.
- **Hauteurs gardées au redimensionnement :** juste après un redimensionnement, la position de défilement dans une très longue conversation peut se recaler d'un cran quand les lignes hors écran sont redessinées. C'était déjà le cas avec les estimations.
- **Dérive du fond :** elle avance par pas d'un dixième de seconde au lieu d'en continu. Le commentaire existant dit que ce pas reste sous le pixel.
- **Rien testé dans la vraie fenêtre :** ni au GPU, ni avec PIER_FRAMES. Mesures et captures sont hors écran.

## 8. État des vérifications

Dernière série, après tous les lots :

| Vérification | Résultat |
|---|---|
| `cargo fmt --check` | OK |
| `cargo clippy --all-targets -- -D warnings` | OK, aucun avertissement |
| `cargo test` | 126 tests de la bibliothèque et 46 du binaire passent ; 18 tests « live » ignorés, comme avant |
| `node --experimental-strip-types extension/check.mjs` | « all checks passed » (19 vérifications de plus) |
| `cargo test --bin pier preview -- --ignored` | 9 séries passent, en 186 s ; captures dans `target/ui-preview/` |
| `cargo build --release` | OK |

Tests ajoutés :
- cible d'un appel d'outil gardée ;
- espaces insécables dans `@` ;
- BOM et copie d'un `settings.json` cassé ;
- Stop rend les images ;
- image qui panique ;
- dépôt bare refusé ;
- worktree d'agent validé ;
- chemins réseau refusés par le nom ;
- contraste des états et des boutons principaux ;
- dans l'extension : options qui lancent un programme, BOM, dossier d'un agent.

Commité en lots, rien n'est poussé. Chaque lot a passé fmt, clippy, `cargo test` et `check.mjs` seul :
1. tes changements d'avant l'audit (JetBrains Mono, tableaux, police de l'interface) ;
2. sécurité ;
3. bugs ;
4. performance ;
5. interface et ce rapport.

Non commités : `audit-prompt.md`, `redesign-prompt.md`, `design/` et `design-b/`.

---

## 9. Deuxième audit (24 décembre 2026)

Tout le code relu par zones, chaque problème vérifié dans le code avant d'être corrigé, puis les corrections relues à neuf : cette relecture a trouvé une vingtaine de défauts dans les corrections elles-mêmes, corrigés aussi, sauf les cas rares listés plus bas.

**Perte de travail ou de données, corrigé**
- Un message envoyé pendant que Pi en préparait un autre pouvait se perdre, et le mauvais revenait dans la zone de saisie (`transcript/mod.rs`, réponses reconnues par leur identifiant).
- Pi s'arrête : les messages en file, avec leurs images, reviennent dans la zone de saisie. Rien ne part plus vers un Pi arrêté.
- Stop rend aussi les images des messages en file. « Fork from here » garde les images du message.
- Fusionner un agent pouvait annuler une fusion de l'utilisateur en cours (`git.rs`, `merge_agent`).
- L'éditeur d'instructions (AGENTS.md…) écrasait un fichier modifié entre-temps, et se perdait à la fermeture de Pier.
- `projects.json`, `archived.json` et un `settings.json` en UTF-16 étaient écrasés quand ils étaient illisibles : ils sont copiés à côté d'abord. Deux fenêtres ne s'annulent plus leurs réglages.
- Le même message envoyé deux fois : chacun garde son point de restauration. Une restauration rend les mêmes octets malgré `.gitattributes` (nouveaux dépôts de points seulement), et n'efface plus un fichier qui était verrouillé.
- Un fournisseur ou un serveur MCP ne remplace plus en silence celui du même nom.

**Plantage, corrigé**
- Une image de plus de 8 192 pixels de côté fermait Pier.

**Mauvaise action, corrigé**
- Échap dans une question, une note ou un champ arrêtait Pi.
- Deux conversations côte à côte : Alt+Y pouvait autoriser la commande de l'autre ; une image collée allait dans les deux.
- Ctrl+S enregistrait le mauvais fichier côte à côte. Entrée dans un menu de New conversation démarrait la conversation.

**Sécurité, corrigé**
- Liste blanche : `-o=.git/hooks/…` et `-t.git/hooks` passaient sans demander.
- Le journal gardait les adresses visitées par le navigateur « privé » et les mots de passe dans les URL.
- `serde_json` 1.0.154 → 1.0.157 (trois avis RUSTSEC).

**Agents, corrigé**
- Un agent était arrêté à la première erreur passagère, avant que Pi ne réessaie.
- Accents abîmés, `$` dans `{previous}`, copies orphelines après Stop, modèle suivant du rôle vision.

**Affichage, corrigé**
- Un gros fichier écrit par Pi manquait dans Changes. Un bloc de code dans une liste s'affichait au-dessus de sa phrase. Les ✓ et ✗ seuls dans une case de tableau restent.
- Un fichier ouvert suit le disque. Une conversation choisie passe devant le fichier qui la cachait. Le menu des branches défile et dit ses erreurs. Un rôle à trois modèles ou plus les met l'un sous l'autre.

**Reste**
- Deux fenêtres de Pier : la même conversation peut s'ouvrir dans les deux ; le navigateur ne démarre probablement que dans une.
- Volet très étroit : le bouton « Restore files… » d'un message long peut sortir du volet.
- New conversation : coller une très grande capture bloque la fenêtre un instant.
- Réduire la fenêtre fait réapparaître une barre latérale cachée.
- Un gros Markdown en Source est recoloré à chaque image.
- Rare : un message refusé pendant que Pi finit un tour peut laisser l'onglet « occupé » jusqu'à sa fermeture.

**Non vérifié** : rien n'a été essayé dans la vraie fenêtre ni avec un vrai modèle (agents, reprise après erreur). Tests, captures et lecture du code seulement.

## 10. Troisième audit (24 décembre 2026)

Tout le programme a été relu, zone par zone : `src/`, `extension/`, `build.rs`, les fichiers de projet et les passages « Pier: » de `vendor/`. Un problème n'est listé que s'il a résisté à une tentative de le prouver faux. « Rejoué » veut dire que le problème a été reproduit avec de vrais fichiers, un vrai dépôt git ou un faux Pi. Le tableau des 740 points vérifiés est dans `audit-checklist.md`.

### 10.1 Critique, corrigé

| Problème et scénario | Où | Correction | Preuve |
|---|---|---|---|
| La même conversation ouverte dans deux fenêtres : la seconde efface les messages de la première (rejoué, 4 messages perdus). | `src/pi/sessions.rs:64`, `src/workspace/tab/mod.rs` | Une conversation est réservée par une fenêtre ; l'autre dit où elle est ouverte. | Test `a_conversation_is_held_by_one_window_at_a_time` |
| Restaurer un point écrasait des fichiers que l'annulation ne contenait pas : fichier ignoré depuis, dossier remplacé, dossier lié hors du projet (rejoué). | `src/checkpoint.rs:341` | Ce qui n'est pas dans l'annulation est laissé en place et nommé. | Tests `restore_never_writes_over…`, `restore_leaves_the_folder_behind_a_junction_alone` |
| Fusionner un agent qui avait créé son propre dépôt git : son travail était supprimé avec sa copie (rejoué). | `src/git.rs:108` | La fusion est refusée et la copie gardée. | Test `an_agents_own_repository_is_not_lost_by_a_merge` |
| Maj+Entrée envoyait le message au lieu d'aller à la ligne. | `src/app/composer.rs:27`, `src/app/new_page.rs` | Une seule règle pour les deux zones de saisie, qui suit aussi le réglage Ctrl+Entrée. | Tests `shift_enter_makes_a_line_and_enter_sends`, `the_setting_that_sends_with_ctrl_enter…` |
| Une image SVG énorme fermait Pier ; une image SVG pouvait aussi lire un fichier du réseau. | `src/attach.rs:185` | Taille bornée, aucun fichier extérieur lu. | Test `an_svg_too_big_or_naming_another_file_is_made_safe` |
| Un dossier reçu avec un faux `npx.cmd`, `git.exe`, etc. : le programme se lançait dès l'ouverture, sans question (rejoué). | `src/pi/process.rs`, `src/addons.rs:354` | Pi ne démarre pas dans un tel dossier et dit quel fichier retirer ; le serveur du navigateur démarre ailleurs. | Test `pi_does_not_start_in_a_folder_that_plants_a_program` |
| Le navigateur de Pi pouvait écraser un fichier du projet en y enregistrant une page, même en mode Plan (rejoué). | `extension/pier-approvals.ts:404` | Enregistrer dans un fichier demande ; refusé en Plan. | `extension/check.mjs` |

### 10.2 Important, corrigé

**Travail et messages**
- Un message refusé pendant que Pi finit un tour laissait l'onglet « occupé » : le message revient dans la zone de saisie (`src/workspace/tab/mod.rs:602`, test `a_message_pi_never_started_on_comes_back_when_stopped`).
- Un message envoyé juste après Stop disparaissait (`src/workspace/tab/mod.rs:111`, test `a_message_sent_while_pi_is_stopping_stays_in_the_editor`).
- « Fork from here » prenait le mauvais message après une compaction (`src/workspace/tab/checkpoints.rs:92`).
- Une image réduite par Pi coupait le message de son point de restauration (test `a_message_whose_picture_pi_made_smaller_keeps_its_checkpoint`).
- Fermer un onglet ou Pier perdait un message non envoyé : Pier demande (`src/app/mod.rs:150` et `:936`, test `closing_a_conversation_with_an_unsent_message_asks`).
- Échap sur New conversation, ou une page ouverte par Pi, effaçait le brouillon (test `a_message_written_on_the_new_page_is_never_lost`).
- Un fichier joint avant de changer de dossier était cherché dans le mauvais projet (`src/app/new_page.rs`, test).
- Une note de Changes se perdait en cliquant une autre ligne (`src/app/review.rs`).
- `projects.json` et l'archive : un fichier illisible un instant était pris pour vide, puis écrasé ; deux fenêtres effaçaient leurs épingles (`src/files.rs:49`, `src/projects.rs`, tests `two_windows_keep_each_others_pins`, `a_list_another_program_holds…`). L'écriture attend maintenant le disque (`src/files.rs:14`).
- Points de restauration : un verrou laissé par un plantage les arrêtait pour toujours ; un seul fichier occupé faisait tout échouer ; un `.gitignore` placé au-dessus du dossier n'était pas suivi (`src/checkpoint.rs:263`, `:428`, trois tests).
- Agents : la fusion prenait la branche et non ce que l'agent avait sorti ; une copie que git ne connaît plus ne pouvait pas être supprimée (`src/git.rs:108`, `:152`, deux tests).
- Agents : un agent était coupé s'il compactait après une erreur ; passer en Plan ne l'atteignait pas (`extension/pier-agents.ts:477`, `:390`, `check.mjs`).

**Sécurité**
- En « Accept edits », Pi pouvait écrire sans demander des fichiers exécutés plus tard : `.husky`, crochets git, `npx.cmd` (`extension/pier-approvals.ts:179`, `check.mjs`).
- Le ✓ de la colonne de droite autorisait une commande coupée, ou une modification qu'on ne voyait pas (`src/app/info.rs:391`, test `a_command_is_never_cut_where_it_is_allowed`).
- Une autorisation restait invisible derrière la page Changes (`src/app/mod.rs`, test).
- Deux fenêtres partageaient le profil du navigateur : il ne démarrait que dans une (`src/app/browser.rs:383`).
- Un chemin de copie avec `..` pouvait sortir du dossier des agents (`src/session/agents.rs:167`, test).
- Le journal gardait huit sortes de clés de plus (`src/diag.rs:330`). Les clés tapées sont masquées à l'écran (`src/app/addons_page.rs`).
- Ouvrir dans l'Explorateur le lien d'un programme le lançait : il est montré dans son dossier (`src/app/mod.rs:64`, test `a_program_is_shown_in_its_folder_and_not_run`).
- RUSTSEC : 1 674 avis comparés aux 600 paquets, aucune faille. Deux paquets « unsound » non utilisés sous Windows ou à la compilation seulement (`glib` 0.18.5, `rand` 0.7.3) ; trois non entretenus (`fxhash`, `proc-macro-error`, `zbus`).

**Réglages**
- Un double clic supprimait un serveur MCP ; un formulaire se vidait en changeant de page ; modifier un fournisseur remplaçait son type d'API ; un `models.json` avec commentaires semblait vide (`src/app/addons_page.rs`, `src/app/settings_page.rs`, `settings_page/roles.rs`).
- Une commande MCP avec des espaces était mal coupée ; une compétence à moitié installée restait (`src/addons.rs`, deux tests).

### 10.3 Mineur, corrigé

- **Panneau étroit** : boutons d'un message long, « Deny », barre de recherche, palette et onglet de fichier sortaient du cadre (`src/app/transcript_view.rs`, `approvals.rs`, `search.rs`, `palette.rs`, `panes.rs:58` ; trois tests).
- **Fenêtre à 640 points** : les commandes des réglages couvraient leur explication ; Everywhere et Updates dépassaient ; « Ready » était coupé en deux sur Health (`src/app/style.rs:1670`, captures `narrow-*.png`).
- **Barre latérale** : cachée, elle ne revient plus quand la fenêtre rétrécit (`src/app/mod.rs:677`, test).
- **Clavier** : Entrée prenait la mauvaise ligne d'un menu filtré ; les flèches faisaient quitter un curseur ; Échap et Ctrl+W agissaient sur la conversation cachée par Changes ; contour visible sur les boutons qui n'en avaient pas (quatre tests).
- **Lecture** : couleurs du code trop pâles en thème clair (2,1:1, maintenant 4,5:1, `src/app/style.rs:297`) ; lignes longues de Changes avec « … » et texte entier au survol ; « Starting Pi… » séparé de son cercle ; textes de tailles différentes sur la même ligne de base.
- **États** : « No model yet » s'affichait quand Pi ne répondait pas ; la recherche des réglages ne trouvait pas une page par son nom (test) ; un même dossier écrit `C:/x` et `C:\x` comptait pour deux.
- **Markdown** : un bloc HTML se collait au titre suivant (test).

### 10.4 Points connus au départ

Tous ceux de la liste sont corrigés, sauf les valeurs hors échelle (voir 10.6).

### 10.5 Mesures

Même banc avant et après, en version finale : `cargo test --release --bin pier frame_cost -- --ignored --nocapture`. Médiane / 95 % / maximum, en ms par image. Le but est 4 ms.

| Cas | Avant | Après |
|---|---|---|
| Conversation courte | 0,43 / 0,53 / 0,75 | 0,44 / 0,51 / 0,69 |
| 2 000 messages | 0,62 / 0,76 / 0,94 | 0,50 / 0,71 / 1,21 |
| 10 onglets, 3 panneaux | 0,54 / 0,75 / 1,22 | 0,51 / 0,73 / 1,10 |
| Changes, 10 000 lignes | 3,91 / 4,12 / 4,79 | 1,35 / 1,63 / 4,02 |
| Une ligne de 1 Mo | 18,99 / 19,70 / 20,31 | 0,19 / 0,22 / 0,57 |
| Markdown, 5 000 lignes | 3,15 / 3,52 / 7,35 | 1,27 / 1,38 / 7,03 |
| Code Rust, 5 000 lignes | 5,39 / 5,68 / 319,60 | 0,89 / 1,50 / 322,62 |
| Frappe dans ce fichier | 20,77 / 21,72 / 322,98 | 17,98 / 19,70 / 322,59 |
| Redimensionner, 2 000 messages | 0,88 / 1,01 / 1,85 | 0,88 / 0,98 / 2,29 |

Les écarts de quelques centièmes sont du bruit : seuls la page Changes, la ligne de 1 Mo, le Markdown et le code ont vraiment gagné. Le maximum du Markdown et du code est la première image, à l'ouverture. La frappe dans un gros fichier de code reste au-dessus du but.

Le banc a d'abord été corrigé : il comptait deux images à la fois et l'arbre d'accessibilité des tests. Les chiffres de la section 1 ne se comparent donc pas à ceux-ci. La recherche de fichiers se fait sur un fil à part : 78 ms pour 100 000 fichiers, sans bloquer la fenêtre. Déplier un dossier de 10 000 fichiers coûte 3,5 ms par image.

Une de mes corrections avait rendu la frappe dans un gros fichier plus lente (318 ms par lettre). Je l'ai vue à la mesure et réparée (`vendor/epaint/src/text/galley_cache.rs:252`).

### 10.6 Ce qui reste

**À décider (habitude ou style)**
- Demander avant « Sign out » ; demander avant de quitter quand Pi travaille.
- Une clé de serveur MCP est en clair dans `mcp.json`, c'est le format de Pi. La fiche le dit, mais pas qu'un `.pi/mcp.json` de projet peut partir dans git.
- Espacements 10, 14, 18, 20 et textes de 11 à 13 points hors échelle : les remplacer change l'aspect de presque tous les écrans.
- Colonne de lecture de 860 points, environ 120 caractères par ligne.
- Un bouton pour revenir au dernier message, un signe quand on survole la zone de saisie avec un fichier, F6 pour changer de zone.

**Reste, sans gravité**
- Fichier de code de 5 000 lignes : environ 320 ms à l'ouverture, une fois, puis 18 ms par lettre tapée. Il faudrait ne recolorer que les lignes changées.
- `auth.json` est écrit sans le verrou de Pi : deux écritures au même instant sont possibles, mais très peu probables.
- Une commande ajoutée par l'utilisateur à la liste blanche garde ses options dangereuses (`rg --pre`).
- Le journal des autorisations garde les commandes sans masquer les clés, et n'est jamais vidé (`src/session/journal.rs:85`).
- Lecteur d'écran : les champs n'ont que leur texte d'exemple comme nom, les dialogues n'ont pas de nom.

### 10.7 Relecture de mes corrections

Trois relectures à froid de tout le changement, chacune sur une partie. Elles ont trouvé des défauts dans mes propres corrections ; chacun a été vérifié dans le code, puis corrigé.

| Problème | Gravité | Correction | Preuve |
|---|---|---|---|
| Trois panneaux côte à côte à exactement 1 020 points de large (ou empilés à 660 de haut) : Pier plantait. | critique | `src/app/panes.rs:42` | Test `panes_fit_a_room_of_exactly_their_least_size` (rejoué : échoue avant) |
| Un `.gitignore` qui contient `*` au-dessus du projet : les points de restauration étaient vides, sans le dire. | important | `src/checkpoint.rs:101` | Test `a_home_folder_kept_in_git_hides_nothing…` (rejoué) |
| Un motif retiré d'un `.gitignore` au-dessus du projet : restaurer supprimait le fichier qu'il cachait. | important | `src/checkpoint.rs:341`, le fichier est gardé et nommé | Même test |
| Après « Fork from here », l'original restait réservé : « ouverte dans une autre fenêtre », à tort. | important | `src/workspace/tab/mod.rs:289` | Test `a_fork_lets_the_original_go…` (rejoué) |
| Fenêtre étroite : un fichier ou une page du navigateur cachait l'autorisation demandée, refusée ensuite faute de réponse. | important | `src/app/panes.rs:722` | Test `an_approval_brings_its_conversation_back…` (rejoué) |
| Tab vers la zone de saisie d'un autre panneau : Alt+Y et le collage visaient encore le premier. | important | `src/app/panes.rs:748` | Test `the_keyboard_in_another_panes_editor…` (rejoué) |
| La page Updates se redessinait sans fin. | important | `src/app/updates_page.rs` | Test `rows_of_different_widths_settle` (rejoué) |
| Faux `taskkill`, `uvx`, `docker`, etc. non reconnus ; un agent lancé dans un sous-dossier n'était pas protégé. | important | `src/pi/process.rs:150`, `extension/pier-agents.ts`, `pier-approvals.ts` | `check.mjs` |
| Taille minimale de la fenêtre renvoyée à chaque réglage changé, à l'ancienne taille de texte. | important | `src/app/style.rs:2258`, une fois par taille, jamais en plein écran | Relecture |
| La liste des fichiers changés recalculait tous les chemins pour chaque modification. | important | `src/app/info.rs:457` | Relecture |
| « Sign in » visait un mauvais serveur pour un dépôt en `http://` ; Push ne pouvait plus ouvrir la connexion de git. | mineur | `src/app/git_view.rs`, `src/git.rs`, `src/updates.rs` | Test `web_address` complété ; la fenêtre de connexion n'a pas été essayée |
| Recherche de fichiers interrompue prise pour « aucun résultat » ; texte d'Add-ons effacé pendant une installation ; avis d'image affiché sur tous les projets ; fournisseur enregistré affiché en retard ; mise en page d'un fichier caché gardée en mémoire ; relance restée armée après une fermeture annulée. | mineur | `files_view.rs`, `addons_page.rs`, `projects_page.rs`, `settings_page.rs`, `mod.rs` | Relecture |

« Rejoué » : la correction a été retirée un instant, le test a échoué, puis elle a été remise.

**Reste de cette relecture** : un faux `python.exe` à la racine d'un projet n'empêche pas Pi de démarrer (des projets honnêtes ont un `python.bat` à cet endroit), donc un serveur MCP lancé par `python` reste exposé.

### 10.8 Vérifications

Sur le code final, après la relecture :

- Tests : 155 (cœur) et 75 (fenêtre) réussis, aucun échec.
- `cargo fmt --check` et `cargo clippy --all-targets -- -D warnings` : rien à signaler.
- `extension/check.mjs` : tout passe.
- Les 10 tests de captures passent ; 92 images diffèrent de celles d'avant l'audit et la liste des écarts a été relue. Les panneaux et Updates ont été regardés de nouveau après la relecture.
- `icons_are_level` : passe.
- Version finale construite : `target/release/pier.exe`, 22,2 Mo.

**Non vérifié** : rien n'a été essayé dans la vraie fenêtre ni avec un vrai modèle, pour ne rien ouvrir sur ton écran. Le lecteur d'écran, le zoom à 200 %, le temps de démarrage et le vrai temps d'affichage n'ont pas été mesurés. `sitepoint.com` a refusé la lecture (erreur 403).

## 11. Grande passe d'amélioration (25 décembre 2026)

Sept lots de fonctions, cinq lots de nettoyage, puis une relecture par dix relecteurs sous cinq angles (données, autorisations, clavier et fluidité, écrans, code).

### 11.1 Trouvé par la relecture et corrigé

| Constat | Où |
|---|---|
| Un message pas encore lu par Pi était perdu si la conversation ou Pier se fermait. | `src/left.rs`, `src/workspace/mod.rs` |
| Deux fenêtres Pier effaçaient l'une à l'autre leurs messages gardés. | `src/left.rs` |
| « Open again » perdait le retour en arrière d'une restauration. | `src/workspace/tab/checkpoints.rs` |
| Restaurer était possible pendant que Pi travaillait dans un dossier au-dessus ou au-dessous. | `src/workspace/mod.rs` |
| Les agents d'un dossier parent, ou d'un sous-dossier refusé, partaient sans demander. | `extension/pier-agents.ts` |
| Entrée sur « Delete… » répondait aussi à la question « Delete? ». | `src/app/sidebar.rs` |
| Sous une question, une recherche ou une image, Ctrl+W et les touches d'autorisation agissaient encore. | `src/app/mod.rs` |
| Échap arrêtait Pi au lieu de fermer la liste `/` ou `@`. | `src/app/composer.rs` |
| Après Ctrl+Tab, aucune zone n'avait le clavier. | `src/app/mod.rs` |
| « Discard » sur une copie ne disait rien d'un fichier modifié et pas enregistré. | `src/app/git_view.rs` |
| La page Changes affichait un fichier hors du projet par un lien. | `src/app/review.rs` |
| Deux tests écrivaient dans `%APPDATA%\pier` et dans le dossier des sessions de Pi. | `src/files.rs`, `src/pi/config.rs` |

### 11.2 Mesures (version finale, sans fenêtre)

| Cas | Médiane | 95 % |
|---|---|---|
| Conversation courte | 0,43 ms | 0,53 ms |
| 2 000 messages | 0,76 ms | 0,89 ms |
| 10 onglets, 3 panneaux | 0,58 ms | 0,81 ms |
| Diff de 10 000 lignes | 1,18 ms | 1,38 ms |
| Taper dans un fichier de 5 000 lignes | 18,25 ms | 18,93 ms |

À 240 Hz, une image dispose de 4,2 ms : seul le dernier cas dépasse. Ouvrir ce même fichier coûte une image de 240 ms.

### 11.3 Vérifications

- 202 tests (cœur) et 161 (fenêtre) réussis, aucun échec. `fmt`, `clippy` et `extension/check.mjs` : rien à signaler.
- Les 24 tests d'images et d'alignement passent. Une partie des images a été regardée, pas toutes.

**Non vérifié** : la vraie fenêtre, un vrai modèle, les notifications, le navigateur intégré, une vraie connexion et une vraie mise à jour.

### 11.4 Ce qui reste

- Après « Discard copy », les conversations de la copie ne se retrouvent plus dans Pier. Les fichiers de Pi restent sur le disque.
- « Open again » ne reprend pas les outils ni les consignes d'un preset.
- L'attente « Pi travaille encore » ne voit pas une deuxième fenêtre Pier.
- Une réponse de plus de 60 Ko en cours d'écriture peut dépasser 4 ms par image.

### 11.5 Réponses en style « Rangé »

- Étapes serrées, `+` et `−` au bout de la ligne du fichier, raison d'un échec visible sans clic, une seule ligne sous la réponse.
- La relecture a trouvé 15 défauts, dont 4 plus anciens que ce changement : tous sont corrigés, sauf un seulement noté dans le code (les tests de la fenêtre gardent le vrai dossier de Pier par défaut). Le principal : déplier une série avec un échec faisait sauter la réponse d'environ 140 points d'un coup. Un test le vérifie image par image.
- Les tests n'écrivent plus de fausses erreurs dans le journal de l'utilisateur.
- 203 tests (cœur) et 165 (fenêtre) réussis.

### 11.6 Les demandes d'accord attendent sans limite

- Nouveau réglage par défaut. Il est lu sous le nom `denyAfterSecs` : l'ancien, `autoDenySecs`, contenait « une minute » dans tous les fichiers déjà enregistrés.
- « Stop » retire la demande aussitôt. Avant, Pi restait bloqué jusqu'à la réponse ou la fin de la minute (vérifié avec le vrai Pi 1.11 et un faux modèle local).
- Un fichier modifié pendant l'attente n'est pas écrasé par une écriture acceptée ensuite.
- La demande d'un agent arrêté disparaît. Une demande vue puis laissée est rappelée une fois, quand l'utilisateur regarde ailleurs.
- Le PC peut se mettre en veille quand Pi ne fait qu'attendre.
- Limite connue : avec l'outil `codemode` de Pi (éteint par défaut), une demande dont le script a expiré reste affichée jusqu'à la réponse ou la fin du travail. Rien ne s'exécute sans accord.
- 205 tests (cœur) et 165 (fenêtre) réussis.

### 11.7 Commandes reliées par `&&`

- Elles passent sans demander quand chaque partie est déjà autorisée. `;`, `|`, `||`, `&` et les redirections demandent toujours.
- Exception : une commande qui peut changer l'effet de la suivante (`cd`, `export`, `printf`, `mv`…) fait demander la chaîne.
- Vérifié en rejouant les contournements trouvés par la relecture, puis 1 500 chaînes acceptées dans Git Bash et PowerShell 5.1. PowerShell 7 n'est pas installé ici : non essayé.
- Trou plus ancien, corrigé : `cp -t../out x` sortait du projet sans demander.
- Limite connue : un lien apporté par `git checkout` ou `tar` au début d'une chaîne n'est pas vu avant la suite.

### 11.8 Mots changés dans une modification

- Quand une ligne en remplace une autre, les mots différents ont un fond plus fort, lisible dans les 18 thèmes.
- Pas de marque : autant de lignes retirées qu'ajoutées est nécessaire (100 au plus d'affilée) ; une ligne presque toute nouvelle ou de plus de 2 000 octets n'est pas comparée. Très changée, elle est marquée d'un seul bloc.
- Relecture : une ligne très dense coûtait jusqu'à 15 ms, les emojis étaient coupés en deux, la dernière ligne d'un fichier sans retour final n'était pas marquée. Corrigé, avec un test pour chacun.
- Fluidité : environ 0,25 ms de plus par image sur 10 000 lignes ; 2 à 3 ms pour des rangées de nombres toutes changées.
- Défaut plus ancien, corrigé : loin dans une conversation, une modification ouverte ne montrait que trois lignes.
- 208 tests (cœur) et 166 (fenêtre) réussis.

### 11.9 Texte de Pi qui coule

- La réponse avance mot par mot au lieu de sauter par paquets. Un paquet est affiché au plus 0,2 s après son arrivée ; son dernier mot, s'il est coupé, attend sa fin.
- Rien quand les animations sont coupées. 30 images par seconde au plus quand une autre fenêtre a le clavier.
- Un lien en cours d'écriture montre ses mots, sans crochets ni adresse.
- Relecture : un mot déjà lu disparaissait un instant, et un texte sans espaces (chinois, longue adresse) restait caché tant que Pi écrivait. Corrigé, avec un test qui échouait avant.
- 2,1 millions de débuts de réponse au hasard : aucune erreur.
- Limites connues : l'étoile d'un mot en italique et le code d'une image se voient environ un dixième de seconde. Une réponse de plus de 300 lignes en cours d'écriture coûte environ 4 ms par image, dont 0,4 ms pour l'effet.
- 208 tests (cœur) et 170 (fenêtre) réussis.

### 11.10 Longues réponses allégées

- Seuls les blocs visibles d'une réponse sont dessinés ; la hauteur des autres est gardée. Vaut aussi une fois la réponse finie.
- Réponse de 300 lignes, ancien et nouveau code mesurés l'un après l'autre : 1,9 ms par image devient 1,0 ms pendant que Pi écrit (images lentes : 3,5 ms devient 2,5 ms) ; 1,5 ms devient 0,33 ms en défilant une fois finie.
- Relecture, corrigé avec un test pour chacun : un décalage de 6 points en revenant à la fin, un saut après un changement de police, le menu d'un lien qui se fermait et les cellules choisies d'un tableau oubliées hors de l'écran, et un ralentissement des longs aperçus de fichiers quand un menu est ouvert.
- Comparé image par image à l'ancien code sur plus de 20 000 images (défilement, largeurs, polices, deux panneaux, repli) : aucun décalage vertical en trop.
- Gain au passage : deux tableaux identiques dans une réponse ne se confondent plus.
- Limites connues : un bloc de code de 300 lignes compte comme un seul morceau et garde son coût (3,8 ms, images lentes 6 ms). Un lecteur d'écran ne reçoit plus que la partie visible d'une réponse, comme pour le reste de la conversation.
- 208 tests (cœur) et 176 (fenêtre) réussis.

### 11.11 Fenêtre étroite

- Le nom d'un fichier ouvert passait sous « Source » : les boutons sont placés d'abord, le nom prend la place qui reste, et les modes ont leur propre ligne quand ils ne tiennent pas.
- Même défaut corrigé ailleurs : Accounts, Models, System (Health et Updates), Add-ons, instructions d'un projet, pied de la palette.
- Un test cherche des mots dessinés l'un sur l'autre dans les pages de réglages, un fichier, une conversation, Changes, la palette et deux panneaux, de 427 à 1200 points de large. Pas couverts : la vue Git et la connexion à un compte.
- Le nom du langage d'un bloc de code n'est plus collé au bord droit.
- 208 tests (cœur) et 177 (fenêtre) réussis.

### 11.12 Défilement au pavé tactile

- Mesuré à 240 Hz : les images étaient régulières (4,2 ms), mais l'élan du geste arrivait en retard et d'un seul coup, jusqu'à 5 000 points en une image, environ 0,3 s après que les doigts avaient quitté le pavé.
- Cause : Windows livre les minuteurs après les demandes de dessin. Reproduit à part : aucun minuteur livré en une seconde d'images continues, 62 avec la correction.
- Pier livre maintenant les minuteurs dus avant chaque image. `frames.csv` note aussi ce que Windows envoie.
- Confirmé sur le vrai pavé : l'élan arrive toutes les 20 ms environ. Plus grand saut en une image : 482 points, contre 1 062 avant.
- 208 tests (cœur) et 178 (fenêtre) réussis.

### 11.13 Sommaire de la conversation

- La barre de défilement est seule. Les traits dessinés dessus deviennent des tirets réguliers à côté, un par message envoyé (24 au plus, chacun en vaut alors plusieurs). Le message en cours est plus clair.
- La souris posée 0,15 s sur les tirets ouvre la liste des messages ; un clic y va. Un simple passage vers la barre n'ouvre rien.
- Relecture, corrigé : la liste restait petite quand la conversation avait grandi, le mauvais message restait allumé après Alt+Haut ou un envoi, et la liste ne partait pas quand la souris était sur la barre. Tests ajoutés, qui échouaient avant.
- Coût : 0,60 ms par image sur 2 000 messages, dans les valeurs d'avant.
- 208 tests (cœur) et 180 (fenêtre) réussis.

### 11.14 Moins de tokens par demande

- Mesuré sur 10 conversations (78 appels) : la description des outils du navigateur faisait environ 43 % des tokens lus, même sans s'en servir.
- Pi les charge maintenant au besoin, avec sa recherche d'outils. Celui qui ouvre une page reste visible : une recherche ordinaire ne le trouvait pas.
- Vérifié avec le vrai Pi 1.12.0 et un faux modèle local : la première demande passe de 27 300 à 10 200 caractères. Ouvrir une page demande toujours l'autorisation.
- La recherche d'outils de Pi passe sans demander, aussi en mode Plan : elle ne fait que trouver. Celle d'une extension demande.
- Confirmé dans Pier avec Haiku 4.5 : la première demande passe de 9 100 à 3 499 tokens (0,0123 $ à 0,0043 $). Une seule recherche a suffi pour lire, cliquer et capturer.
- Pas vérifié : à quel point un modèle pense au navigateur quand on ne le demande pas.

### 11.15 Filmer une fenêtre

- Dans le menu +, « Film a window… » : Pier amène la fenêtre choisie devant, la filme jusqu'au retour dans Pier (1 minute au plus) et joint au message 6 images au plus des 5 dernières secondes, avec leurs temps.
- Restent d'abord l'image qui apparaît et disparaît, avec celles d'avant et d'après ; puis les changements brusques ; puis des images réparties dans le temps.
- 60 images regardées par seconde au plus, sur un fil de priorité basse, pour laisser la carte graphique au jeu.
- La ligne qui donne les temps à Pi ne s'affiche pas : chaque image envoyée a son temps dessous. Sur plusieurs lignes, les images se lisent dans l'ordre (les dernières étaient en haut).
- Essayé dans Pier par l'utilisateur sur une vraie fenêtre : ça marche.
- Pas vérifié : un jeu en plein écran exclusif (images noires possibles, Pier le dit alors) et le coût à côté d'un jeu.

### 11.16 Trouver ce qui a cassé le projet

- Onglet Restore, « Find what broke it » : une commande qui échoue (« Pier checks ») ou qui ouvre le projet (« I check »). Pier essaie les points de retour dans une copie, du plus récent au plus ancien puis par moitiés, et nomme le message après lequel ça ne marche plus. Aucun modèle n'est appelé.
- La copie est dans `%LOCALAPPDATA%\pier\find`, avec ce que git ignore (dépendances, réglages ; 3 Go au plus) sans ce qu'un build refait. Elle est supprimée à la fin, ou au prochain démarrage si Pier a été fermé au milieu.
- Trois relectures ont trouvé des cas où un mauvais message était accusé, ou un vrai fichier touché ; corrigés, avec un test pour les principaux : liens de `node_modules` vers le projet, restes d'un essai, points défaits par un retour, dépôt git dans le projet, paquets changés entre-temps, commande qui contient le chemin du projet.
- Pier ne nomme personne si la même version marche puis échoue, ou si la liste des paquets a changé depuis.
- Mesuré : 16 097 fichiers de dépendances (153 Mo) copiés en 7 s.
- Limites : une base de données ignorée par git garde les changements d'un essai à l'autre ; un défaut réparé puis revenu peut faire nommer le premier message ; un changement fait à la main ou par une autre conversation compte pour le message d'avant (c'est écrit sous le résultat).
- Pas vérifié : dans Pier ouvert, sur un vrai projet de l'utilisateur ; pnpm ; un vrai `pip install -e`.

### 11.17 Documents : Word, Excel, PowerPoint et PDF

- Pier les affiche dans la page d'un fichier ouvert, sans Office : les pages d'un PDF, les diapositives, toutes les feuilles, et Word en vraies pages (section 11.18 pour les modifier).
- Pi les lit : Pier lui donne leur texte à la place de leurs octets. Un PDF numérisé est lu par Windows (40 pages au plus).
- Pi en crée avec un seul outil, `make_document`, à partir d'un fichier Markdown ou CSV. Pour changer le document, il modifie ce fichier et le refait.
- Tokens, mesurés en lettres à écrire pour le même document : 868 contre 2 513 en Word, 477 contre 1 389 en Excel, 746 contre 2 946 en PowerPoint. L'outil coûte moins de 620 lettres par demande.
- Pas de programme à installer : deux petites bibliothèques (`flate2`, `roxmltree`) ; les PDF passent par ce que Windows a déjà.
- Fluidité (limite 4,16 ms à 240 Hz, médiane et maximum) : Excel 20 000 lignes 0,95 et 2,49 ms, PowerPoint 80 diapositives 0,39 et 3,49.
- Relecture : 59 remarques, 56 vraies, corrigées. Les principales : un fichier piégé fermait Pier ; la lecture d'un PDF par Pi échouait à cause du pilote graphique ; « 2,40 € » devenait un autre montant ; une formule mal écrite rendait le fichier illisible ; un document modifié par l'utilisateur pouvait être remplacé sans demander ; une image sur un autre ordinateur du réseau était ouverte.
- Deuxième relecture, sur les corrections : 20 autres défauts, corrigés. Les principaux : « 1.500 € » lu comme 1,5 ; `COUNTIF` faux avec `*`, une date ou un pourcentage ; un commentaire Markdown sur plusieurs lignes imprimé dans le document ; un tableau large coupé au bord du PDF ; un minuscule fichier Word qui remplissait la mémoire.
- Autorisations, défaut plus ancien : pour un nom avec une espace insécable ou un dossier qui commence par `@`, la carte regardait un autre fichier que celui que Pi écrit. En « Accept edits », un lien nommé ainsi laissait écrire hors du projet sans demander. Corrigé, avec des tests.
- En écrivant la documentation (`docs/`, 17 pages) : les erreurs de Pi manquaient dans les journaux réglés sur « Errors », la page Health ne voyait pas le Node livré avec Pi, et un message de fusion ne nommait pas les fichiers. Corrigés.
- Limites : ni graphiques ni notes de l'orateur dans ce que Pi crée, pas de modèle d'entreprise, pas de recherche Ctrl+F dans Excel et PowerPoint, formats d'avant 2007 non lus.
- Pas vérifié : les fichiers créés n'ont pas été ouverts dans le vrai Office, absent de ce PC. Ils ont été relus par Pier et comparés à la norme.

### 11.18 Documents : les modifier dans Pier

- Word s'affiche en vraies pages (marges, en-têtes, pieds, notes, colonnes, tableaux, images) et se modifie dans la page. PowerPoint et Excel se modifient sur place, toutes les feuilles comprises. Un PDF s'ouvre dans le lecteur d'Edge : sélection à la souris, copie, recherche, largeur du panneau.
- L'enregistrement ne réécrit que ce qui a changé. Le reste du fichier garde ses octets, même ce que Pier n'affiche pas.
- Si Pi ou un autre programme change le fichier pendant la frappe, rien ne se perd : Pier demande quelle version garder.
- WebView2 démarre à part : la fenêtre ne s'arrête plus que 0,13 s à la première ouverture, contre 0,65 s.
- Relectures : une cinquantaine de défauts trouvés, vérifiés un par un et corrigés. Les principaux : des lettres frappées pendant une relecture du fichier étaient perdues, et l'enregistrement suivant pouvait vider le document ; une ligne ajoutée perdait le texte de sa dernière cellule ; un fichier Word piégé ouvrait un site ; `=SOMME(B2*1,2)` comptait deux nombres ; un nombre copié d'un fichier Excel à l'autre était divisé par 1 000.
- Essais au hasard sur Word : plus de 250 séries de 20 à 60 gestes, chacune annulée, refaite, enregistrée puis relue, sans différence à la fin.
- Limites : en-têtes, notes, images et zones de texte de Word non modifiés ; pas d'ajout de diapositive, de ligne ou de colonne de feuille ; cliquer une cellule n'écrit pas son nom dans la formule en cours ; un texte collé dans Word perd son style ; un formulaire PDF rempli n'est pas gardé.
- Les vingt corrections d'Excel issues de la seconde relecture ont leurs tests, mais n'ont pas eu de troisième relecture.
- Pas vérifié : aucun fichier modifié n'a été ouvert dans le vrai Office, absent de ce PC. Le retour du clavier dans la page après Alt+Tab n'a pas été essayé, pour ne pas prendre l'écran de l'utilisateur.

### 11.19 Fichiers Markdown

- La page est centrée dans une fenêtre large, sur la même colonne que la conversation. Les titres se distinguent mieux par leur taille et l'espace au-dessus.
- Les réglages en tête de fichier (`title: …` entre deux lignes `---`) ne sont plus pris pour un titre. Ils restent dans Source.
- Les emojis et les ✓ étaient trois à quatre pixels trop bas : un décalage ancien, devenu faux, est retiré.

### 11.20 PDF : les boutons de Pier

- La barre du lecteur d'Edge est retirée, avec son menu qui ne se refermait pas. Page, zoom, impression et recherche sont dans l'en-tête du fichier, avec les infobulles de Pier.
- La recherche de Pier sert aussi aux PDF et à Word : Ctrl+F ou F3, le nombre de résultats, Entrée pour avancer, Échap pour fermer et revenir à la page.
- En moins par rapport à la barre d'Edge : le sommaire, la rotation, le plein écran et le numéro de la page qui suit le défilement.
- Essayé dans une vraie fenêtre hors de l'écran. Pas essayé : le bouton Imprimer, qui aurait pu ouvrir une fenêtre à l'écran.

### 11.21 Excel : des cases jusqu'aux bords

- La grille s'arrêtait deux colonnes et cinq lignes après les données, et ses traits continuaient seuls : de longues cases vides à droite et en bas. De vraies cases remplissent la fenêtre, et les flèches vont au-delà, jusqu'aux limites d'Excel.
- Tout sélectionner puis copier ne prend plus les colonnes vides après la dernière remplie.
