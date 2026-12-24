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
