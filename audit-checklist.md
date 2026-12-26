# Checklist de l'interface (24 décembre 2026)

Les 740 points relevés sur les sites de la section 6 de `audit-prompt.md`, traduits pour une application de bureau. Le détail des corrections est dans `audit-report.md`, section 10.

- **Résultat** : 374 OK, 56 corrigés, 53 à faire, 247 sans objet, 11 non vérifiés (dont le site refusé).
- Une ligne qui porte plusieurs numéros regroupe les points d'un élément que Pier n'a pas, ou qui ont la même réponse.
- Les images `*.png` sont dans `target/ui-preview` ; elles se refont avec `cargo test --bin pier preview -- --ignored`.
- « Relecture » veut dire que le point a été contrôlé en lisant le code, sans test.
- « À faire » n'est pas toujours un défaut : c'est souvent un ajout, ou un choix de style qui te revient.
- `sitepoint.com` a refusé la lecture (erreur 403). `fmhy.net` n'a pas servi : aucun outil ne manquait. `docs.rs/egui` et `rustsec.org` ont servi de documentation et de liste de failles.

| Source | Point vérifié | Écran ou fichier | Résultat | Preuve |
|---|---|---|---|---|
| S1.1 · checklist.design | Un seul style de bouton par défaut | Toute la fenêtre | OK | `style.rs` (`style::set`), captures `settings*.png` |
| S1.2 · checklist.design | Forme définie une fois (marge, bord, arrondi) | Toute la fenêtre | OK | `style::radius`, `CONTROL_H` |
| S1.3 · checklist.design | Bouton principal et secondaire distincts | Dialogues, Updates | OK | `style::primary` ; `updates.png` |
| S1.4 · checklist.design | Le libellé dit ce que fait le clic | Dialogues | OK | « Stop and close », « Don't save », « Delete » (`mod.rs`, `sidebar.rs`) |
| S1.5 · checklist.design | Survol, focus et désactivé dessinés | Toute la fenêtre | corrigé | `style::focus_ring` ajouté aux boutons de fenêtre, onglets, plis, lignes de liste |
| S1.6 · checklist.design | Texte des champs assez grand | Champs | OK | Style Body (14 pt) ; `conversation-dark.png` |
| S1.7 · checklist.design | Le libellé dit quoi écrire, sans capitales | Formulaires | OK | `settings-models-form.png` |
| S1.8 · checklist.design | L'exemple est plus clair que le texte tapé | Champs | OK | `hint_text` partout ; `narrow-new.png` |
| S1.9 · checklist.design | Valeur du bon type, format indiqué | MCP, modèles | corrigé | Commande avec espaces gardée entière (`addons.rs`), exemple `git.example.com` |
| S1.10 · checklist.design | Une icône aide à distinguer les champs | Recherches | OK | Loupe dans `style::search` |
| S1.11 · checklist.design | Un texte d'aide explique le champ | Réglages | OK | Une aide par ligne (`settings_page.rs`, `Row::help`) |
| S1.12 · checklist.design | Le nom de l'onglet laisse prévoir son contenu | Colonne de droite | OK | Overview, Changes, Files, History, Git |
| S1.13 · checklist.design | Contenu sous les onglets ou à droite du menu | Colonne de droite, réglages | OK | `split.png`, `settings.png` |
| S1.14 · checklist.design | Onglet actif bien distinct | Onglets | OK | `conversation-done.png` |
| S1.15 · checklist.design | Onglets par ordre d'usage | Colonne de droite | OK | Overview en premier (`info.rs`) |
| S1.16 · checklist.design | États défaut, actif, survol | Onglets | OK | `tab_item` dans `status_bar.rs` |
| S1.17 · checklist.design | Infobulle courte qui ajoute quelque chose | Toute la fenêtre | OK | `Tip` (280 pt au plus) ; relecture des textes |
| S1.18 · checklist.design | Infobulle contrastée avec le fond | Toute la fenêtre | OK | Bord et ombre (`style::floating`) ; `tip-*.png` |
| S1.19 · checklist.design | Une seule infobulle, qui ne cache pas sa cible | Toute la fenêtre | OK | `show_tip` ; `tip-pane-head.png` |
| S1.20 · checklist.design | Une infobulle longue peut se fermer | Toute la fenêtre | OK | Elle part dès que le pointeur s'éloigne |
| S1.21 · checklist.design | Déclencheur de menu reconnaissable | Menus | OK | Chevron ou ⋯ (`style::picked`) ; clic droit |
| S1.22 · checklist.design | Même construction pour toutes les lignes | Menus | OK | `menu::Item` seul modèle |
| S1.23 · checklist.design | Séparateurs ou titres dans un long menu | Menus | OK | `menu::separator`, `menu::heading` |
| S1.24 · checklist.design | Action dangereuse en rouge et en dernier | Menu d'une conversation | OK | `Item::danger` ; « Delete… » (`sidebar.rs`) |
| S1.25 · checklist.design | Un niveau de sous-menu au plus | Menus | OK | Aucun sous-menu dans `menu.rs` |
| S1.26 · checklist.design | Une ligne désactivée dit pourquoi | History, Overview | OK | `on_disabled_hover_text` (`info.rs`, `addons_page.rs`) |
| S1.27 · checklist.design | Le menu reste dans la fenêtre | Menus | corrigé | Popups d'egui ; la palette était plus large qu'une petite fenêtre (`palette.rs`) |
| S1.28 · checklist.design | Raccourcis visibles, à droite | Menus | OK | Touches dans les infobulles et `menu::Item::detail` |
| S1.29 · checklist.design | Titre qui nomme l'action | Dialogues | OK | « Delete "…"? », « Save the changes to "…"? » |
| S1.30 · checklist.design | Boutons explicites | Dialogues | OK | Voir S1.4 |
| S1.31 · checklist.design | Toujours un moyen de fermer | Dialogues | OK | Échap et clic dehors (`should_close`) |
| S1.32 · checklist.design | Taille adaptée à la fenêtre | Dialogues | OK | 380 pt pour 640 pt au moins (`MIN_SIZE`) |
| S1.33 · checklist.design | Fond assombri | Dialogues | OK | `egui::Modal` |
| S1.34 · checklist.design | Un texte donne de quoi décider | Dialogues | OK | « Not saved, they are lost when the tab closes. » |
| S1.35 · checklist.design | En-tête fixe au défilement | Tableaux Markdown | à faire | L'en-tête défile avec le texte ; seuls tableaux de Pier, courts |
| S1.36 · checklist.design | Lignes séparées | Tableaux Markdown | OK | `markdown.rs` ; `steps-open.png` |
| S1.37 · checklist.design | Marges égales | Tableaux Markdown | OK | `markdown.rs`, une seule marge de cellule |
| S1.38 · checklist.design | Données trouvables par recherche | Conversation | OK | Ctrl+F (`search.rs`) |
| S1.39–S1.42 · checklist.design | Actions, tri, filtre et pages d'un tableau | — | sans objet | Les seuls tableaux sont ceux qu'écrit Pi dans un message |
| S1.43 · checklist.design | Signe visible quand ça charge | Pi, listes, fichiers | OK | `style::spinning`, « Looking… » |
| S1.44 · checklist.design | Le texte dit ce qui charge | Pi, modèles | OK | « Starting Pi… », « Asking Pi for its models… » |
| S1.45 · checklist.design | Seulement pour une vraie attente | Fichiers | OK | Mesure : lecture d'un fichier sans attente visible |
| S1.46 · checklist.design | Lisible en clair et en sombre | Toute la fenêtre | OK | Couleur `t.dim`, test `every_look_reads_at_aa` |
| S1.47 · checklist.design | Une image pour une longue attente | Démarrage de Pi | OK | Marque du projet et barre ; `git-view.png` |
| S1.48–S1.52 · checklist.design | Squelettes de chargement | — | sans objet | Aucun squelette : tout vient du disque local |
| S1.53 · checklist.design | Message court sur une chose | Notifications Windows | OK | `notify.rs` |
| S1.54 · checklist.design | Dans un coin | Notifications Windows | OK | Placées par Windows |
| S1.55 · checklist.design | Seulement après un événement | Notifications Windows | OK | Fin de Pi ou demande d'autorisation (`mod.rs:442`) |
| S1.56 · checklist.design | Pas seulement la couleur | Notifications Windows | OK | Texte complet |
| S1.57 · checklist.design | Assez longtemps à l'écran | Notifications Windows | OK | Durée réglée dans Windows |
| S1.58 · checklist.design | Se ferme | Notifications Windows | OK | Géré par Windows |
| S1.59 · checklist.design | Dit ce qui s'est passé et quoi faire | Erreurs de Pi | corrigé | Notices avec bouton ; « Pi did not answer… » au lieu de « No model yet » (`catalog.rs`) |
| S1.60 · checklist.design | Place définie, près du contenu | Notices | OK | `style::notice` ; `error-card.png` |
| S1.61 · checklist.design | Une information peut se fermer | Notices | OK | Bouton × (`accounts_page.rs`) |
| S1.62 · checklist.design | Une icône répète le type | Risques | OK | Icône d'alerte (`approvals.rs`) |
| S1.63 · checklist.design | Aspect distinct info, succès, attention, erreur | Notices | OK | `t.green`, `t.yellow`, `t.red` |
| S1.64 · checklist.design | Action utile sur place | Notices | OK | « Try again », « Set up a provider… » |
| S1.65–S1.70 · checklist.design | Bandeau d'application | — | sans objet | Pas de bandeau ; les notices sont dans leur page (S1.59 à S1.64) |
| S1.71 · checklist.design | Un interrupteur allume une seule fonction | Réglages | OK | `style::switch` ; deux choix opposés utilisent `segmented` |
| S1.72 · checklist.design | Transition visible | Réglages | OK | `motion::toggle` |
| S1.73 · checklist.design | Allumé en couleur, éteint discret | Réglages | OK | `settings-notifications.png` |
| S1.74–S1.77 · checklist.design | Cases à cocher | — | sans objet | Pier n'a que des interrupteurs |
| S1.78 · checklist.design | Chaque choix a un libellé | Choix groupés | OK | `style::segmented`, rôle RadioButton |
| S1.79 · checklist.design | Deux choix au moins, tous visibles | Choix groupés | corrigé | Ils sortaient du cadre à 640 pt ; `narrow-everywhere.png` |
| S1.80 · checklist.design | Un choix par défaut | Choix groupés | OK | `Settings::default` |
| S1.81 · checklist.design | Aspect différent des autres champs | Choix groupés | OK | `settings-conversations.png` |
| S1.82 · checklist.design | Le libellé aussi est cliquable | Choix groupés | OK | Le bouton entier |
| S1.83 · checklist.design | États dessinés | Choix groupés | OK | `focus_ring` et survol dans `segmented` |
| S1.84 · checklist.design | Fond, bord et ombre choisis | Cartes | OK | `style::card` |
| S1.85 · checklist.design | Un seul style de carte | Cartes | OK | `style::card` partout |
| S1.86 · checklist.design | Marges sur une échelle | Cartes | à faire | Valeurs hors échelle 10, 14, 18, 20 (rapport, section 5) : change l'aspect, à décider |
| S1.87 · checklist.design | Tient à toute largeur | Cartes | corrigé | `style::setting_row`, Health en 2 × 2 ; 20 captures `narrow-*.png` |
| S1.88 · checklist.design | Actions après le texte | Cartes | OK | À droite ou dessous |
| S1.89 · checklist.design | Point pour une nouveauté, nombre pour un compte | Rail | OK | Point de Health, nombre d'autorisations ; `split.png` |
| S1.90 · checklist.design | Couleurs d'état constantes | Rail, onglets | OK | Jaune attend, vert travaille |
| S1.91 · checklist.design | Pastille au bord de l'élément | Rail, onglets | OK | `split.png` |
| S1.92 · checklist.design | Aperçu avant d'enregistrer | Image d'un projet | OK | L'icône change aussitôt ; `settings-project.png` |
| S1.93 · checklist.design | Moyen évident de changer | Image d'un projet | OK | « Choose a picture… » |
| S1.94 · checklist.design | Initiale à défaut d'image | Projets | OK | Lettre et couleur |
| S1.95 · checklist.design | Formats indiqués | Image d'un projet | OK | « Square, 128 × 128 px or larger; PNG, JPEG or BMP » |
| S1.96 · checklist.design | Changement confirmé | Image d'un projet | OK | Visible sur place |
| S1.97 · checklist.design | Autres dessins proposés | Projets | OK | Une grille d’icônes ; `settings-project.png` |
| S1.98 · checklist.design | Recadrage | Image d'un projet | OK | Coupée au carré du milieu, écrit dans l'aide |
| S1.99 · checklist.design | Navigation à gauche, détails à droite | Colonnes | OK | `conversation-dark.png` |
| S1.100 · checklist.design | Assez large sans tout prendre | Colonnes | corrigé | `Node::least`, `cramped` (`panes.rs`) |
| S1.101 · checklist.design | Superposé quand il faut de l'attention | Colonnes | sans objet | Les colonnes se poussent, elles ne couvrent rien |
| S1.102 · checklist.design | En-tête et moyen de fermer | Colonnes | OK | Bouton de la barre du haut (`status_bar.rs`) |
| S1.103 · checklist.design | Le contenu défile | Colonnes | OK | `style::scrolled` |
| S1.104 · checklist.design | Plusieurs moyens de fermer | Colonnes | à faire | Un bouton, pas de raccourci clavier |
| S1.105 · checklist.design | Pied fixe pour les actions | Formulaires des réglages | OK | Zone de saisie toujours en bas ; ailleurs l'action suit le champ |
| S1.106 · checklist.design | Tailles sur une seule échelle | Texte | à faire | Quelques tailles hors échelle (11,5, 12, 13, 20) : à décider |
| S1.107 · checklist.design | Styles nommés par rôle | Texte | OK | `TextStyle::Heading/Body/Small` |
| S1.108 · checklist.design | Polices et graisses listées | Texte | OK | `style::fonts`, `style::bold` |
| S1.109 · checklist.design | Interligne par style | Messages | OK | `markdown.rs:293` |
| S1.110 · checklist.design | Espacement des lettres | « PINNED » | OK | `sidebar.rs` |
| S1.111 · checklist.design | Règle pour la taille de fenêtre | Texte | corrigé | Taille minimum suivant la taille du texte (`apply_settings`, `MIN_SIZE`) |
| S1.112 · checklist.design | Plus petite taille définie | Texte | OK | `MICRO` = 11 pt |
| S1.113 · checklist.design | Utilisable à 200 % | Fenêtre | non vérifié | Vu à 150 % et texte 125 % ; 200 % non dessiné |
| S1.114 · checklist.design | Cible écrite | Couleurs | OK | WCAG AA, `style.rs:270` |
| S1.115 · checklist.design | 4,5 pour le texte, 3 pour les commandes | 13 thèmes | OK | Tests `every_look_reads_at_aa`, `text_reads_over_any_picture_in_every_look` |
| S1.116 · checklist.design | Focus visible partout | Toute la fenêtre | corrigé | Anneau ajouté : `window.rs`, `panes.rs`, `sidebar.rs`, `status_bar.rs`, `review.rs`, `transcript_view.rs` |
| S1.117 · checklist.design | Mêmes touches partout | Menus, listes | corrigé | Entrée prenait la mauvaise ligne ; test `enter_in_a_filtered_menu_takes_the_row_tab_went_to` |
| S1.118 · checklist.design | Rôle et état de chaque élément | Toute la fenêtre | corrigé | `widget_info` ajouté aux plis, lignes, captures |
| S1.119 · checklist.design | Essayé avec un lecteur d'écran | — | non vérifié | Il faut la vraie fenêtre |
| S1.120 · checklist.design | Libellés, rôles et ordre notés | Code | OK | Dans le code et ses tests (`get_by_role_and_label`) |
| S1.121 · checklist.design | Accessibilité dans la définition du fini | Projet | à faire | Pas de règle écrite pour le projet |
| S1.122 · checklist.design | Une seule échelle d'espacement | Toute la fenêtre | à faire | `style::space` existe ; il reste des nombres seuls (section 5) |
| S1.123 · checklist.design | Espaces nommés | Toute la fenêtre | à faire | Même point |
| S1.124 · checklist.design | Grille de colonnes | Conversation | OK | `COLUMN`, `in_column` |
| S1.125 · checklist.design | Seuils nommés par comportement | Panneaux | OK | `cramped`, `narrow` |
| S1.126 · checklist.design | Espace interne distinct de la mise en page | Toute la fenêtre | OK | `button_padding` et `space::*` |
| S1.127 · checklist.design | Densités | — | sans objet | Pas de données denses ; la taille du texte se règle |
| S1.128 · checklist.design | Lignes de base alignées | Texte de tailles différentes | corrigé | `style::baseline` ; test ignoré `icons_are_level` |
| S1.129–S1.132 · checklist.design | Fil d'Ariane | — | sans objet | Pier n'en a pas : un niveau de réglages, un bouton de retour |
| S1.133 · checklist.design | Palette nommée | Thèmes | OK | `Theme` |
| S1.134 · checklist.design | Couleurs nommées par usage | Thèmes | OK | `t.fg`, `t.dim`, `t.line`, `t.card`… |
| S1.135 · checklist.design | Couleurs par état | Thèmes | OK | `style::set` |
| S1.136 · checklist.design | Succès, attention, erreur en clair et sombre | Thèmes | OK | Test `every_look_reads_at_aa` |
| S1.137 · checklist.design | Paires de contraste vérifiées | Thèmes | OK | Même test |
| S1.138 · checklist.design | Clair et sombre ont leurs valeurs | Thèmes | OK | `look-*.png` (26 captures) |
| S1.139 · checklist.design | Une couleur peu lisible reste décorative | Code coloré | corrigé | `style::code` rend les teintes lisibles en clair |
| S1.140 · checklist.design | Une icône ou un texte double la couleur | États | OK | « Waiting for you », « 1 failed », + et − |
| S1.141 · checklist.design | Niveaux : valeur, usage, composant | `style.rs` | OK | `Look`, `Theme`, fonctions de `style.rs` |
| S1.142 · checklist.design | Noms prévisibles | `style.rs` | OK | Voir S1.134 |
| S1.143 · checklist.design | Chaque nom expliqué | `style.rs` | OK | Commentaires `///` |
| S1.144 · checklist.design | Règle nom ou nombre | `style.rs` | à faire | Voir S1.122 |
| S1.145 · checklist.design | Mêmes noms en maquette et en code | — | sans objet | Pas d'outil de maquette dans le dépôt |
| S1.146 · checklist.design | Changements suivis | Dépôt | OK | git |
| S1.147 · checklist.design | Le titre dit le contenu et se clique | Étapes de Pi | OK | `fold_header`, ligne entière |
| S1.148 · checklist.design | L'icône montre ouvert ou fermé | Étapes de Pi | OK | Chevron qui tourne |
| S1.149 · checklist.design | Tout type de contenu | Étapes de Pi | OK | Texte, diff, image |
| S1.150 · checklist.design | États dessinés | Étapes de Pi | corrigé | Focus ajouté |
| S1.151 · checklist.design | Plusieurs ouverts à la fois | Étapes de Pi | OK | Oui, chacun garde son état |
| S1.152 · checklist.design | Piste et poignée définies | Curseurs | OK | `style::slider` |
| S1.153 · checklist.design | Par pas ou continu, choisi | Curseurs | OK | Pas entiers |
| S1.154 · checklist.design | Poignée distincte | Curseurs | OK | `settings-appearance-picture.png` |
| S1.155 · checklist.design | Bouts nommés | Curseurs | à faire | Seule la valeur est écrite |
| S1.156 · checklist.design | État pendant le glissement | Curseurs | OK | `style::slider` |
| S1.157 · checklist.design | Cadre clair | Recherches | OK | `style::search` |
| S1.158 · checklist.design | Dit que c'est une recherche | Recherches | OK | « Search settings » |
| S1.159 · checklist.design | Résultats pendant la frappe | Recherches | OK | Palette, réglages, fichiers |
| S1.160 · checklist.design | Envoi visible et signe d'attente | Recherches | corrigé | « Looking… » pour les fichiers ; pas d'envoi, elle est immédiate |
| S1.161 · checklist.design | Recherches précédentes | Palette | à faire | Non proposées ; les conversations récentes le sont |
| S1.162 · checklist.design | Portée claire | Recherches | OK | Le texte d'exemple la nomme |
| S1.163 · checklist.design | Icônes reconnaissables à leur taille | Icônes | OK | `icons150-*.png` |
| S1.164 · checklist.design | Même trait et même taille | Icônes | OK | Une seule famille (Lucide, `icons.rs`) |
| S1.165 · checklist.design | Couleur décidée | Icônes | OK | `t.dim`, `t.fg` |
| S1.166 · checklist.design | Nommées d'après le dessin | Icônes | OK | `icons.rs` |
| S1.167–S1.173 · checklist.design | Champ numérique à boutons | — | sans objet | Pier n'en a pas (curseurs et listes) |
| S1.174–S1.180 · checklist.design | Sélecteur de date | — | sans objet | Aucune date à choisir |
| S1.181 · checklist.design | Icône dans un écran vide | New conversation, Projects | OK | Marque ou icône ; `narrow-projects.png` |
| S1.182 · checklist.design | Le titre nomme ce qui manque | Listes vides | OK | « No model yet », « No skill yet » |
| S1.183 · checklist.design | Explication courte | Listes vides | OK | `addons_page.rs`, `catalog.rs` |
| S1.184 · checklist.design | Bouton pour créer le premier | Listes vides | OK | « Set up a provider… » |
| S1.185 · checklist.design | « Rien encore » différent de « aucun résultat » | Catalogue | OK | « Nothing found. » (`addons_page.rs:638`) |
| S1.186 · checklist.design | Un échec n'est pas montré comme vide | Modèles | corrigé | `catalog.rs`, état `silent` |
| S1.187–S1.195 · checklist.design | Grand tableau de données | — | sans objet | Pier n'en a pas |
| S1.196 · checklist.design | Catégories logiques | Réglages | OK | Trois groupes, Appearance en premier |
| S1.197 · checklist.design | Comptes au même endroit | Réglages | OK | Accounts et Models |
| S1.198 · checklist.design | Nouvelle authentification | — | sans objet | Pas de compte Pier |
| S1.199 · checklist.design | Notifications par type | Réglages | OK | Fin de Pi, autorisation |
| S1.200 · checklist.design | Facturation | — | sans objet | Pier est gratuit |
| S1.201 · checklist.design | Langue, dates, thème | Réglages | OK | Thème ; Pier est en anglais seulement |
| S1.202 · checklist.design | Actions dangereuses confirmées | Réglages | à faire | « Sign out » n'a pas de confirmation : proposé |
| S1.203 · checklist.design | Types groupés | Notifications | OK | `settings-notifications.png` |
| S1.204 · checklist.design | Canal par type | Notifications | OK | Barre des tâches et Windows ensemble, écrit dans l'aide |
| S1.205 · checklist.design | Fréquence | — | sans objet | Une par événement |
| S1.206 · checklist.design | Tout couper d'un coup | Notifications | sans objet | Deux interrupteurs seulement |
| S1.207 · checklist.design | Signe d'enregistrement | Réglages | OK | Effet immédiat ; une erreur d'écriture est affichée |
| S1.208 · checklist.design | Image ou initiale du compte | Accounts | OK | Logo de la forge |
| S1.209 · checklist.design | Nom visible | Accounts | OK | `accounts.png` |
| S1.210 · checklist.design | Détails groupés | Accounts | OK | Une carte par forge |
| S1.211 · checklist.design | Comptes liés, à déconnecter | Accounts | OK | « Sign out » |
| S1.212 · checklist.design | Enregistrer inactif sans changement | Everywhere | OK | « Save » gris ; `narrow-everywhere.png` |
| S1.213 · checklist.design | Suppression à part | — | sans objet | Pas de compte Pier |
| S1.214–S1.220 · checklist.design | Centre d'aide | — | sans objet | Pas de centre d'aide : aide sous chaque réglage |
| S1.221–S1.226 · checklist.design | Visite guidée | — | sans objet | Pas de visite ; New conversation propose quatre premiers messages |
| S1.227–S1.233 · checklist.design | Centre de notifications | Overview | sans objet | Windows garde les notifications ; Pier ne liste que ce qui attend |
| S1.234 · checklist.design | Aperçu suffisant pour choisir | Liste des conversations | OK | Titre et détail (`open_detail`) |
| S1.235 · checklist.design | Auteur | — | sans objet | Un seul utilisateur |
| S1.236 · checklist.design | Temps relatif puis date | Conversations | OK | `ago` (`mod.rs:295`), date des points de restauration |
| S1.237 · checklist.design | Actions selon l'usage | Conversations | OK | × au survol, le reste au clic droit |
| S1.238 · checklist.design | Rien ne pousse la lecture | Conversation | OK | `stick_to_bottom` seulement si on est en bas |
| S1.239 · checklist.design | Filtre visible | Files | OK | Le champ reste |
| S1.240 · checklist.design | Chargement par morceaux | Conversations | OK | « more » par projet |
| S1.241 · checklist.design | Liste vide menant à une action | Conversations | OK | Bouton + |
| S1.242 · checklist.design | Une clé n'est jamais montrée | Models | OK | « Key saved » seulement ; jamais les caractères |
| S1.243–S1.246 · checklist.design | Création et droits de clés | — | sans objet | Pier range les clés d'autres services, il n'en crée pas |
| S1.247 · checklist.design | Lien vers la page de la clé | Models | OK | « A key from console.anthropic.com. » |
| S1.248 · checklist.design | La recherche reste dans le champ | Recherches | OK | `style::search` |
| S1.249 · checklist.design | Nombre de résultats, même zéro | Réglages, Ctrl+F | OK | « 0 settings for … », `search.rs` |
| S1.250 · checklist.design | Titre, type et extrait | Palette | OK | Extrait du message trouvé (`palette.rs`) ; le mot n'y est pas surligné |
| S1.251 · checklist.design | Icône du type | Palette | OK | `Item::icon` |
| S1.252 · checklist.design | Filtres par date | Palette | sans objet | Quelques résultats par groupe |
| S1.253 · checklist.design | « Aucun résultat » aide | Réglages | corrigé | Une page se trouve par son nom ; test `the_settings_search_finds_a_page_by_its_name` |
| S1.254 · checklist.design | Récents quand le champ est vide | Palette | OK | Onglets, conversations et dossiers récents |
| S1.255 · checklist.design | Logo, nom, une ligne ; installés à part | Packages, MCP | OK | `addons-discover.png` |
| S1.256 · checklist.design | Catégories | MCP, Packages | à faire | Recherche seulement |
| S1.257 · checklist.design | Recherche par nom | MCP, Skills | OK | `addons_page.rs` |
| S1.258 · checklist.design | État écrit à côté du point | MCP | OK | `addons_page.rs` |
| S1.259 · checklist.design | Retirer dit ce qui s'arrête | MCP, Packages | corrigé | Un double clic ne supprime plus sans demander (`addons_page.rs`) |
| S1.260 · checklist.design | Détail : accès, options | MCP | OK | Fiche `addons-sheet.png` |
| S1.261 · checklist.design | Demander un module absent | MCP | OK | Ajout à la main |
| S1.262 · checklist.design | Plus récent d'abord | History | OK | `info.rs` |
| S1.263 · checklist.design | Versions nommées | History | OK | Le message qui les a créées |
| S1.264 · checklist.design | Voir sans restaurer | History | OK | Changes et diff |
| S1.265 · checklist.design | Différence visible | Changes | OK | `diff_view.rs` |
| S1.266 · checklist.design | Restaurer confirme et explique | History | OK | `confirm_restore` |
| S1.267 · checklist.design | Dernier enregistrement | Fichiers | OK | Point « non enregistré » sur l'onglet |
| S1.268 · checklist.design | Note sur une ligne précise | Changes | corrigé | Une note n'est plus perdue en cliquant ailleurs (`review.rs`) |
| S1.269–S1.275 · checklist.design | Discussions en commentaire | — | sans objet | Notes à Pi, pas de commentaires entre personnes |
| S1.276–S1.282 · checklist.design | Formulaire en étapes | — | sans objet | Aucun |
| S1.283–S1.289 · checklist.design | Tableau de bord | — | sans objet | Pas de page d'accueil : la dernière conversation s'ouvre |
| S1.290 · checklist.design | Dernier message en bas, sans gêner la lecture | Conversation | OK | `stick_to_bottom` (`transcript_view.rs:232`) |
| S1.291 · checklist.design | Entrée envoie, Maj+Entrée va à la ligne | Les deux zones de saisie | corrigé | Maj+Entrée envoyait ; test `shift_enter_makes_a_line_and_enter_sends` |
| S1.292 · checklist.design | Auteur montré, non répété | Conversation | OK | En-tête « Pi » par réponse ; vos messages à droite |
| S1.293 · checklist.design | Heure des messages | Conversation | à faire | Pas d'heure sur les messages ; durée à la fin d'une réponse |
| S1.294 · checklist.design | Accusé de lecture | — | sans objet | Un seul lecteur, Pi |
| S1.295 · checklist.design | Fichiers et images joints, visibles | Conversation | corrigé | `composer-attached.png` ; une très grande image ne bloque plus |
| S1.296 · checklist.design | Réactions | — | sans objet | Conversation avec un agent |
| S1.297 · checklist.design | Champs d'identification gardés après un échec | — | sans objet | Pier n'a pas de mot de passe ; la connexion passe par la forge ou Pi |
| S1.298–S1.302 · checklist.design | Mot de passe, oubli, création de compte | — | sans objet | Même raison |
| S1.303 · checklist.design | L'erreur dit quoi essayer | Accounts | OK | « Signed out by the forge: sign in again » |
| S1.304 · checklist.design | Titre en haut, modifiable | Fichier ouvert | OK | `files_view.rs` ; Rename pour une conversation |
| S1.305 · checklist.design | Plan des titres | Fichier Markdown | à faire | Pas de plan |
| S1.306 · checklist.design | Collage propre | Zone de saisie | OK | Texte brut |
| S1.307 · checklist.design | Lecture et édition distinctes | Fichier Markdown | OK | Preview et Source ; `file-source.png` |
| S1.308 · checklist.design | Historique comparable et restaurable | History | OK | Points de restauration |
| S1.309 · checklist.design | Enregistrement automatique | Fichier ouvert | sans objet | Enregistrement voulu (Ctrl+S), avec point et question à la fermeture |
| S1.310 · checklist.design | Commentaire sur une sélection | Changes | OK | Note à Pi sur une ligne (`review.rs`) |
| S1.311 · checklist.design | Partage visible | — | sans objet | Rien n'est partagé |
| S1.312 · checklist.design | L'identifiant ressort | Listes | OK | Titre en clair, détail en gris |
| S1.313 · checklist.design | Peu de détails, le reste au survol | Listes | corrigé | Infobulle avec le texte entier d'un titre coupé (`sidebar.rs`, `help`) |
| S1.314 · checklist.design | Actions au survol, à droite | Listes | corrigé | Aussi au clavier désormais |
| S1.315 · checklist.design | Sélection multiple | Conversations | à faire | Pas de sélection multiple |
| S1.316 · checklist.design | Tri et filtre gardés | Conversations | OK | `settings.json` |
| S1.317 · checklist.design | « Plus » plutôt que défilement sans fin | Conversations | OK | « N more » (`sidebar.rs:997`) |
| S1.318 · checklist.design | Titres de groupe | Conversations | OK | Projets repliables ; ils ne restent pas collés en haut |
| S1.319 · checklist.design | Première utilisation | New conversation | OK | S'ouvre seule |
| S1.320–S1.328 · checklist.design | Questionnaire de satisfaction | — | sans objet | Pier n'en a pas, exprès (S10.2) |
| S1.329–S1.335 · checklist.design | Page d'accueil | — | sans objet | Pas de page d'accueil |
| S1.336 · checklist.design | Nom en haut | Projet, agent | OK | `narrow-project.png` |
| S1.337 · checklist.design | État écrit | Agents, MCP | OK | `agents.png` |
| S1.338 · checklist.design | L'essentiel d'abord | Projet | OK | Look puis instructions |
| S1.339 · checklist.design | Moyen clair de modifier | Projet | OK | Champs directs |
| S1.340 · checklist.design | Éléments liés | Agents | OK | Copie de travail et changements ; `agents-worktree.png` |
| S1.341 · checklist.design | Retour à la liste | Projet | OK | Flèche ; Échap |
| S1.342 · checklist.design | Actions dangereuses à part | Projet | OK | En bas, avec confirmation |
| S1.343 · checklist.design | Action, auteur et heure | Diagnostics | OK | Heure, source et texte ; le plus récent en bas, comme un journal |
| S1.344 · checklist.design | Auteur identifié | Diagnostics | OK | pi, approval, browser… |
| S1.345 · checklist.design | Type écrit | Diagnostics | OK | `diagnostics.png` |
| S1.346 · checklist.design | Ce qui a changé | Diagnostics | OK | Texte de la ligne |
| S1.347 · checklist.design | Filtre par date | Diagnostics | sans objet | Un fichier par jour |
| S1.348 · checklist.design | Filtre par type | Diagnostics | OK | Puces |
| S1.349 · checklist.design | Export | Diagnostics | OK | « Copy a bug report », « Open the logs folder » |
| S1.350 · checklist.design | Choix de période | — | sans objet | Pier ne montre que la conversation en cours |
| S1.351 · checklist.design | Chiffres principaux visibles | Overview | OK | Contexte et coût |
| S1.352–S1.355 · checklist.design | Graphiques, comparaison, répartition | — | sans objet | Pas de graphique |
| S1.356 · checklist.design | Attente et message si vide | Overview | OK | `split.png`, conversation neuve |
| S1.357–S1.362 · checklist.design | Rapport exporté | — | sans objet | Aucun |
| S1.363 · checklist.design | Dit ce qui est arrêté et pourquoi | Pi arrêté | OK | `error-card.png`, Health |
| S1.364 · checklist.design | Heure de retour | — | sans objet | Programme local |
| S1.365 · checklist.design | État en direct | Health | OK | `health.png` |
| S1.366 · checklist.design | Demander de l'aide | Diagnostics | OK | Rapport de bug |
| S1.367 · checklist.design | Même aspect | Carte d'erreur | OK | `error-card.png` |
| S1.368–S1.372 · checklist.design | Page introuvable | Browser | sans objet | Pages du site affiché, pas de Pier |
| S1.373 · checklist.design | Même champ de recherche partout | Recherches | OK | `style::search` |
| S1.374 · checklist.design | Résultats décrits et comptés | Réglages | OK | Voir S1.249 |
| S1.375 · checklist.design | Signe pendant la recherche | Files | corrigé | « Looking… » ; la recherche ne bloque plus la fenêtre |
| S1.376 · checklist.design | Suggestions | Palette | OK | Récents |
| S1.377 · checklist.design | Catégories | Palette | OK | Groupes |
| S1.378 · checklist.design | Tri modifiable | Recherches | sans objet | Peu de résultats, par pertinence |
| S1.379 · checklist.design | Mots surlignés | Ctrl+F | OK | `search.rs` ; pas dans la palette |
| S1.380–S1.389 · checklist.design | Page de connexion | — | sans objet | La forge ouvre la sienne |
| S1.390 · checklist.design | Adresse toujours visible | Browser | OK | `browser-narrow.png` |
| S1.391 · checklist.design | Fermeture fixe | Browser | OK | × de l'onglet |
| S1.392 · checklist.design | Ouvrir dans le navigateur habituel | Browser | à faire | Pas de bouton ; l'adresse se copie |
| S1.393 · checklist.design | Copier l'adresse | Browser | OK | Champ d'adresse |
| S1.394 · checklist.design | Progrès de chargement | Browser | OK | Reload devient Stop (`browser.rs:600`) |
| S1.395 · checklist.design | La saisie ne cache pas la conversation | Conversation | OK | `split-narrow.png` |
| S1.396 · checklist.design | Saisie toujours là | Conversation | OK | `narrow-conversation.png` |
| S1.397 · checklist.design | Envoyé à droite, reçu à gauche | Conversation | OK | `conversation-dark.png` |
| S1.398 · checklist.design | Répondre à un message précis | Conversation | OK | « Fork from here » |
| S1.399 · checklist.design | Actions sur un message | Conversation | corrigé | Elles sortaient d'un panneau étroit ; test `a_messages_buttons_stay_in_a_narrow_window` |
| S1.400 · checklist.design | Accusés | — | sans objet | Voir S1.294 |
| S1.401 · checklist.design | Aperçu des images | Conversation | OK | `image-viewer.png` |
| S1.402 · checklist.design | Signe quand l'autre écrit | Conversation | OK | Ligne « Running… » et cercle |
| S1.403 · checklist.design | Bouton pour revenir au dernier message | Conversation | à faire | Aucun ; proposé |
| S1.404 · checklist.design | Le champ reste en place | Recherches | OK | Palette et réglages |
| S1.405 · checklist.design | Champ prêt à l'ouverture | Palette, Ctrl+F | OK | `request_focus` |
| S1.406 · checklist.design | Résultats pendant la frappe | Recherches | OK | Voir S1.159 |
| S1.407 · checklist.design | Récents avant de taper | Palette | OK | Voir S1.254 |
| S1.408 · checklist.design | Filtres sans cacher | — | sans objet | Pas de filtres |
| S1.409 · checklist.design | Squelette | — | sans objet | Voir S1.48 |
| S1.410 · checklist.design | Aide sans résultat | Fichiers | OK | « No matching file (ignored files are not listed) » |
| S1.411 · checklist.design | Effacer en un clic | Recherches | à faire | Pas de × dans tous les champs ; Échap efface |
| S1.412–S1.420 · checklist.design | Page de notifications | — | sans objet | Voir S1.227 |
| S1.421–S1.427 · checklist.design | Liste de mise en route | — | sans objet | Aucune ; Health dit ce qui manque |
| S1.428–S1.435 · checklist.design | Feuille d'actions mobile | — | sans objet | Application de bureau ; voir menus et dialogues |
| S1.436 · checklist.design | Dit qu'on peut déposer un fichier | Zone de saisie | à faire | Le bouton + suffit au clic ; le dépôt n'est pas annoncé |
| S1.437 · checklist.design | Change quand un fichier est au-dessus | Zone de saisie | à faire | Aucun signe pendant le survol ; proposé |
| S1.438 · checklist.design | Progrès | Zone de saisie | corrigé | « Preparing image… » |
| S1.439 · checklist.design | Limites dites | Zone de saisie | OK | Erreur avec la limite (`attach.rs`) |
| S1.440 · checklist.design | Échec expliqué | Zone de saisie | corrigé | Le message part quand l'image suivante est bonne (`new_page.rs`) |
| S1.441 · checklist.design | Retirer, renommer | Zone de saisie | OK | × sur chaque pièce |
| S1.442 · checklist.design | Plusieurs fichiers rangés | Zone de saisie | OK | `composer-attached.png` |
| S1.443 · checklist.design | Filtre près de la liste | Files, menus | OK | `files-tree.png` |
| S1.444–S1.445 · checklist.design | Options de filtre | — | sans objet | Un champ de texte seulement |
| S1.446 · checklist.design | Filtre actif montré | Files | OK | Le texte reste |
| S1.447 · checklist.design | Effacer | Files | OK | Échap ou champ vidé |
| S1.448 · checklist.design | Nombre de résultats | Files | à faire | Non affiché |
| S1.449 · checklist.design | Vide expliqué | Files | OK | Voir S1.410 |
| S1.450 · checklist.design | Action claire pour modifier | Fichier | OK | Source |
| S1.451 · checklist.design | Enregistrer visible mais inactif | Everywhere | OK | Voir S1.212 |
| S1.452 · checklist.design | Actif au premier changement | Everywhere | OK | `projects_page.rs` |
| S1.453 · checklist.design | Cercle pendant l'enregistrement | — | sans objet | Écriture locale immédiate |
| S1.454 · checklist.design | Confirmation | Everywhere | OK | L'état passe à « Saved » |
| S1.455 · checklist.design | Pas d'erreur avant la saisie | Formulaires | OK | `on_disabled_hover_text` |
| S1.456 · checklist.design | Ne juge pas pendant la frappe | Formulaires | OK | Bouton inactif seulement |
| S1.457 · checklist.design | Vérifie en quittant le champ | Formulaires | OK | À l'envoi, avec la raison |
| S1.458 · checklist.design | L'erreur part en revenant | Formulaires | corrigé | Erreur de lecture effacée quand le fichier va bien (`settings_page.rs`) |
| S1.459 · checklist.design | Supprimer se trouve facilement | Conversations | OK | Clic droit |
| S1.460 · checklist.design | Raison demandée | — | sans objet | Aucune question |
| S1.461 · checklist.design | Conséquences dites | Conversations | OK | « goes to the Recycle Bin: put it back from there » |
| S1.462 · checklist.design | Sans culpabiliser | Dialogues | OK | Relecture des textes |
| S1.463 · checklist.design | Bouton sous les champs | Formulaires | OK | `settings-models-form.png` |
| S1.464 · checklist.design | Attente après le clic | MCP, Updates | OK | `updates_page.rs` |
| S1.465 · checklist.design | Succès dit | MCP | OK | `addons_page.rs:363` |
| S1.466 · checklist.design | Échec dit | MCP, comptes | OK | Même ligne |
| S1.467 · checklist.design | Champ fautif désigné | Formulaires | à faire | Le message est sous le formulaire, pas sous le champ |
| S1.468 · checklist.design | Aide là où il faut | Health, Diagnostics | OK | Rapport de bug |
| S1.469–S1.470 · checklist.design | Moyens de contact | — | sans objet | Projet personnel |
| S1.471–S1.476 · checklist.design | Code de vérification | Accounts | sans objet | Donné et vérifié par la forge |
| S2.1 · frontendchecklist.io | Rien ne clignote plus de trois fois par seconde | Toute la fenêtre | OK | `pulsing_dot` : 0,6 fois par seconde |
| S2.2 · frontendchecklist.io | Suit « réduire les animations » | Toute la fenêtre | OK | `SPI_GETCLIENTAREAANIMATION` (`motion.rs:55`) |
| S2.3 · frontendchecklist.io | Parallaxe | — | sans objet | Aucune |
| S2.4 · frontendchecklist.io | Défilement normal | Toute la fenêtre | OK | Molette adoucie en 120 ms, sans changer la distance (`ease_wheel`) |
| S2.5 · frontendchecklist.io | Saut immédiat possible | Ctrl+F | OK | Animations coupées : immédiat |
| S2.6 · frontendchecklist.io | Fenêtre visible des lecteurs d'écran | Toute la fenêtre | OK | AccessKit activé (`Cargo.toml`) ; les tests lisent cet arbre |
| S2.7 · frontendchecklist.io | Chaque champ a un nom | Champs | à faire | Seulement le texte d'exemple : `get_by_label` ne trouve pas « Search settings » |
| S2.8 · frontendchecklist.io | Chaque commande a un nom | Toute la fenêtre | corrigé | `show_tip` nomme les icônes ; noms ajoutés aux lignes |
| S2.9 · frontendchecklist.io | Changements annoncés | Autorisations, fin de Pi | à faire | Pas de zone annoncée ; Windows lit la notification |
| S2.10–S2.13 · frontendchecklist.io | Règles d'attributs ARIA | — | sans objet | Pas de HTML : AccessKit fixe les attributs |
| S2.14 · frontendchecklist.io | Boutons et lignes de menu nommés | Menus | OK | `menu.rs:280` |
| S2.15 · frontendchecklist.io | Rôles abandonnés | — | sans objet | Pas de HTML |
| S2.16 · frontendchecklist.io | Chaque dialogue a un nom | Dialogues | à faire | `egui::Modal` n'en donne pas ; le titre est lu dedans |
| S2.17 · frontendchecklist.io | Rien d'accessible dans du caché | — | sans objet | Ce qui est caché n'est pas dessiné |
| S2.18 · frontendchecklist.io | Jauges nommées | Contexte | OK | « Context … » (`status_bar.rs:507`) |
| S2.19 · frontendchecklist.io | Barres de progrès nommées | Démarrage | non vérifié | Non contrôlé |
| S2.20 · frontendchecklist.io | Rôles avec leur état | Plis, choix | corrigé | `WidgetInfo::selected` |
| S2.21–S2.23 · frontendchecklist.io | Parents de rôles | — | sans objet | Pas de HTML |
| S2.24 · frontendchecklist.io | Interrupteurs nommés | Réglages | OK | `style::switch(ui, …, nom)` |
| S2.25 · frontendchecklist.io | Infobulles | Toute la fenêtre | OK | Leur texte devient la description (`style.rs:2429`) |
| S2.26 · frontendchecklist.io | Lignes d'arbre nommées | Files | OK | Libellé du fichier |
| S2.27 · frontendchecklist.io | Valeurs ARIA | — | sans objet | Pas de HTML |
| S2.28 · frontendchecklist.io | Décor caché | Fond | OK | Peint, sans élément |
| S2.29 · frontendchecklist.io | Dialogues au clavier | Dialogues | OK | Tab reste dedans, Échap ferme (`egui::Modal`) |
| S2.30 · frontendchecklist.io | Notifications accessibles | Notifications | OK | Notifications Windows |
| S2.31 · frontendchecklist.io | Infobulle au focus clavier | Toute la fenêtre | à faire | Au pointeur seulement ; le lecteur d'écran a le texte |
| S2.32 · frontendchecklist.io | Plis au clavier | Étapes de Pi | corrigé | Focus et état ajoutés |
| S2.33 · frontendchecklist.io | Carrousel | — | sans objet | Aucun |
| S2.34 · frontendchecklist.io | Onglets au clavier | Onglets | à faire | Tab, Entrée et Ctrl+Tab marchent ; pas les flèches |
| S2.35 · frontendchecklist.io | Liens clairs | Liens | OK | « GitHub · github.com/… » |
| S2.36 · frontendchecklist.io | Pas seulement une couleur ou une place | Textes | OK | Relecture des textes |
| S2.37 · frontendchecklist.io | Pas de lien vide | Liens | OK | `git_view.rs`, `accounts_page.rs` |
| S2.38 · frontendchecklist.io | Mots neutres | Textes | OK | Relecture des textes ; « allowlist » |
| S2.39 · frontendchecklist.io | Mots simples | Textes | corrigé | « Pi clamps it » devient « Pi lowers it » |
| S2.40 · frontendchecklist.io | Niveaux de titres | Réglages | à faire | AccessKit reçoit du texte, pas des titres |
| S2.41 · frontendchecklist.io | Sans CSS | — | sans objet | Pas de CSS |
| S2.42 · frontendchecklist.io | Identifiants uniques | Toute la fenêtre | OK | egui signale un doublon ; aucun sur les captures |
| S2.43 · frontendchecklist.io | Zones de navigation | Fenêtre | à faire | Pas de zones nommées |
| S2.44–S2.55 · frontendchecklist.io | Balises de tableaux et de listes | — | sans objet | Pas de HTML |
| S2.56 · frontendchecklist.io | Libellé lié au champ | Formulaires | à faire | Même point que S2.7 |
| S2.57 · frontendchecklist.io | Boutons images nommés | Icônes | OK | `alt_text`, `icon_button` |
| S2.58 · frontendchecklist.io | Connexion accessible | Accounts | OK | Dans le navigateur, collage permis |
| S2.59 · frontendchecklist.io | Rien demandé deux fois | New conversation | OK | Mode et modèle repris |
| S2.60 · frontendchecklist.io | Un seul libellé | Formulaires | OK | Relecture |
| S2.61 · frontendchecklist.io | Nom lu = texte vu | Boutons | OK | egui prend le texte du bouton |
| S2.62 · frontendchecklist.io | Coller toujours permis | Champs | OK | Aucun blocage |
| S2.63 · frontendchecklist.io | Listes nommées | Réglages | non vérifié | Nom des listes déroulantes non contrôlé |
| S2.64 · frontendchecklist.io | Boutons nommés | Toute la fenêtre | OK | Voir S2.8 |
| S2.65 · frontendchecklist.io | Rien de tapé n'est perdu | Zones de saisie | corrigé | Brouillons gardés et question avant de fermer ; test `closing_a_conversation_with_an_unsent_message_asks` |
| S2.66 · frontendchecklist.io | Glisser a un équivalent clavier | Panneaux, projets | à faire | Panneaux : bouton Layout et « Show here » ; ordre des projets : souris seulement |
| S2.67 · frontendchecklist.io | Tout au clavier | Toute la fenêtre | corrigé | ×, + et lignes atteints par Tab |
| S2.68 · frontendchecklist.io | Focus placé exprès | Dialogues, pages | corrigé | Panneau côte à côte (`panes.rs`) |
| S2.69 · frontendchecklist.io | Focus jamais caché | Menus | corrigé | La ligne choisie défile en vue (`menu.rs`) |
| S2.70 · frontendchecklist.io | Ordre logique | Toute la fenêtre | OK | Ordre de dessin d'egui, de gauche à droite |
| S2.71–S2.72 · frontendchecklist.io | Lien d'évitement | Fenêtre | à faire | Pas de touche pour changer de zone (voir S13.26) |
| S2.73 · frontendchecklist.io | Pas de focus automatique | Zone de saisie | OK | Voulu : c'est l'action attendue ; pas si un autre champ a le focus |
| S2.74–S2.76 · frontendchecklist.io | Vidéo et son | — | sans objet | Aucun |
| S2.77 · frontendchecklist.io | Aide toujours au même endroit | Réglages | OK | Sous chaque titre |
| S2.78 · frontendchecklist.io | Essai avec un lecteur d'écran | — | non vérifié | Il faut la vraie fenêtre |
| S2.79 · frontendchecklist.io | Zoom 400 % | Fenêtre | non vérifié | Non dessiné ; taille minimum de la fenêtre |
| S2.80 · frontendchecklist.io | Contraste suffisant | 13 thèmes | OK | Test `every_look_reads_at_aa` |
| S2.81 · frontendchecklist.io | Portrait et paysage | Fenêtre | OK | `narrow-*.png` (640 × 900), `split.png` |
| S2.82 · frontendchecklist.io | Texte à 200 % | Réglages | à faire | 125 % au plus dans Pier |
| S2.83 · frontendchecklist.io | Raccourcis uniques | Clavier | OK | `shortcuts` (`mod.rs`) |
| S2.84 · frontendchecklist.io | Cadres nommés | Browser | OK | Titre de la page sur l'onglet |
| S2.85 · frontendchecklist.io | Langue | — | sans objet | Pas de HTML |
| S2.86 · frontendchecklist.io | Même lien, même endroit | Liens | OK | Relecture |
| S2.87–S2.88 · frontendchecklist.io | Zones principales | Fenêtre | à faire | Voir S2.43 |
| S2.89 · frontendchecklist.io | Liens distincts dans un texte | Messages | à faire | Distingués par la couleur seulement |
| S2.90 · frontendchecklist.io | Rien ne se recharge seul | Browser | OK | Pier ne recharge pas |
| S2.91 · frontendchecklist.io | Objets avec texte | Captures de Pi | corrigé | « Pi's screenshot, see it full size » |
| S2.92 · frontendchecklist.io | Pas d'ordre artificiel | Toute la fenêtre | OK | Aucun ordre forcé |
| S2.93 · frontendchecklist.io | Cibles assez grandes | Boutons | OK | 24 pt au moins, 28 le plus souvent |
| S2.94 · frontendchecklist.io | Pas de « image de » | Icônes | OK | Relecture des `alt_text` |
| S2.95 · frontendchecklist.io | Pas d'image de texte | Toute la fenêtre | OK | Texte réel partout |
| S3.1–S3.2 · Front-End-Performance-Checklist | HTML réduit, ordre des fichiers | — | sans objet | Pas de page web |
| S3.3 · Front-End-Performance-Checklist | Peu de cadres web | Browser | OK | Un WebView2 seulement quand on ouvre un onglet |
| S3.4 · Front-End-Performance-Checklist | Préparer ce qui va servir | Listes, modèles | OK | Lues sur un fil à part (`from_disk`, `catalog.rs`) |
| S3.5–S3.11 · Front-End-Performance-Checklist | Règles CSS | — | sans objet | Pas de CSS |
| S3.12 · Front-End-Performance-Checklist | Format compact des polices | Polices | sans objet | Polices de Windows et une petite police embarquée |
| S3.13 · Front-End-Performance-Checklist | Connexion anticipée | — | sans objet | Rien n'est téléchargé |
| S3.14 · Front-End-Performance-Checklist | Polices légères | Polices | OK | 272 Ko dans `assets` |
| S3.15 · Front-End-Performance-Checklist | Texte visible sans attendre | Démarrage | OK | Polices lues avant la première image |
| S3.16 · Front-End-Performance-Checklist | Images réduites | Pièces jointes | OK | Réduites avant l'envoi (`attach.rs`) |
| S3.17 · Front-End-Performance-Checklist | Bon format | Pièces jointes | OK | JPEG ou PNG (`attach.rs`) |
| S3.18 · Front-End-Performance-Checklist | Vectoriel | Icônes | OK | SVG (`icons.rs`) |
| S3.19 · Front-End-Performance-Checklist | Place réservée | Images | OK | Taille connue avant le dessin (`transcript_view.rs`) |
| S3.20 · Front-End-Performance-Checklist | Pas de base64 | Images | OK | Texture faite une fois ; base64 seulement vers Pi |
| S3.21 · Front-End-Performance-Checklist | Chargées si visibles | Conversation | OK | Seules les lignes visibles sont dessinées |
| S3.22 · Front-End-Performance-Checklist | Taille proche de l'affichage | Images | corrigé | SVG borné à 8 192 pixels (`attach.rs`) |
| S3.23–S3.24 · Front-End-Performance-Checklist | Fichiers JavaScript | — | sans objet | Pas de page web |
| S3.25 · Front-End-Performance-Checklist | Ne pas bloquer la fenêtre | Fichiers, images | corrigé | Recherche et images sur un fil à part ; `frame_cost` |
| S3.26 · Front-End-Performance-Checklist | Bibliothèques utiles et à jour | `Cargo.toml` | OK | RUSTSEC : aucune faille connue sur 600 paquets |
| S3.27 · Front-End-Performance-Checklist | Dépendances légères | `Cargo.toml` | OK | Aucune ajoutée |
| S3.28 · Front-End-Performance-Checklist | Mesurer | `frame_cost` | corrigé | Banc corrigé : il comptait deux images à la fois |
| S3.29 · Front-End-Performance-Checklist | Cache et travail hors du fil principal | Diff, fichiers | corrigé | `review.rs`, `files_view.rs`, `galley_cache.rs` |
| S3.30 · Front-End-Performance-Checklist | HTTPS | Mises à jour, catalogues | OK | Adresses `https://` seulement |
| S3.31 · Front-End-Performance-Checklist | Poids | Programme | OK | `pier.exe` : 22,2 Mo ; l'équivalent web ne s'applique pas |
| S3.32 · Front-End-Performance-Checklist | Démarrage en moins de 3 s | Démarrage | non vérifié | Il faut ouvrir la fenêtre |
| S3.33–S3.34 · Front-End-Performance-Checklist | Premier octet, cookies | — | sans objet | Pas de serveur |
| S3.35 · Front-End-Performance-Checklist | Peu de demandes | Réseau | OK | Mises à jour et catalogues, à la demande |
| S3.36–S3.40 · Front-End-Performance-Checklist | Réglages de serveur | — | sans objet | Pas de serveur |
| S4.1 · designer.tips | Deux ou trois polices | Texte | OK | Une pour le texte, une pour le code |
| S4.2 · designer.tips | Titre, sous-titre et corps distincts | Réglages | OK | `settings.png` |
| S4.3 · designer.tips | Interligne de 120 à 150 % | Messages | OK | 1,5 (`markdown.rs:293`) |
| S4.4 · designer.tips | Lignes de 45 à 75 caractères | Messages | à faire | Colonne de 860 pt, environ 120 caractères : proposé |
| S4.5 · designer.tips | Peu de couleurs | Thèmes | OK | Un accent, trois couleurs d'état |
| S4.6 · designer.tips | Contraste vérifié | 13 thèmes | OK | Test `every_look_reads_at_aa` |
| S4.7 · designer.tips | Grille constante | Réglages | OK | Même colonne de 720 pt |
| S4.8 · designer.tips | Rien d'inutile | Toute la fenêtre | corrigé | × caché sur la seule conversation |
| S4.9 · designer.tips | Vide voulu | Réglages | OK | `settings.png` |
| S4.10 · designer.tips | Images nettes | Icônes | OK | `icons150-*.png` |
| S4.11 · designer.tips | Rien aligné à l'œil | Lignes | corrigé | `style::baseline`, « Review » remis au niveau |
| S4.12 · designer.tips | Le plus important ressort | Autorisation | OK | Un seul bouton plein, « Allow » |
| S5.1 · hackdesign.org | Ce qu'on voit d'abord | New conversation | OK | Zone de saisie au centre |
| S5.2 · hackdesign.org | Peu d'insistances | Toute la fenêtre | OK | Un bouton plein par carte |
| S5.3 · hackdesign.org | Lisible en plissant les yeux | Toute la fenêtre | OK | Vu sur les planches réduites |
| S5.4 · hackdesign.org | Décor discret | Fond | OK | Test de lecture sur image |
| S5.5 · hackdesign.org | Le vide montre les liens | Réglages | OK | Titres de groupe |
| S5.6 · hackdesign.org | Tableaux sans traits inutiles | Tableaux Markdown | OK | Traits fins |
| S5.7 · hackdesign.org | Icônes seules avec prudence | Barres | OK | Infobulle sur chacune |
| S5.8 · hackdesign.org | Règle par type de texte | Boutons | OK | Verbe court, majuscule au premier mot |
| S5.9 · hackdesign.org | Réponse rapide | Toute la fenêtre | corrigé | Mesures : voir rapport 10.5 |
| S5.10 · hackdesign.org | Changements animés | Panneaux | OK | `motion.rs` |
| S5.11 · hackdesign.org | Rien ne bouge sous le pointeur | Conversations | non vérifié | Non essayé pendant que Pi travaille |
| S5.12 · hackdesign.org | Vraie hiérarchie | Texte | OK | 20, 14 et 12 pt |
| S6.1 · cantunsee.space | Texte et icône centrés | Boutons | OK | `icons_are_level` |
| S6.2 · cantunsee.space | Arrondis et hauteurs égaux | Boutons | OK | `CONTROL_H` |
| S6.3 · cantunsee.space | Un seul bouton plein | Dialogues | OK | `style::primary` |
| S6.4 · cantunsee.space | Libellé contrasté | Bouton principal | OK | Test : `t.primary_fg` sur `t.primary` |
| S6.5 · cantunsee.space | Mêmes majuscules | Boutons | OK | Premier mot seulement |
| S6.6 · cantunsee.space | Suppression en rouge | Dialogue Delete | OK | `sidebar.rs:654` |
| S6.7 · cantunsee.space | Une famille d'icônes | Barres | OK | `icons.rs` |
| S6.8 · cantunsee.space | Icônes lisibles sur image | Fond en image | OK | `backdrop-picture-*.png` |
| S6.9 · cantunsee.space | Sous-titre plus discret, même bord | Listes | OK | `settings.png` |
| S6.10 · cantunsee.space | Mots jamais coupés | Health | corrigé | « Ready » était coupé en deux ; `narrow-health.png` |
| S6.11 · cantunsee.space | Exemple de recherche aligné sur l'icône | Recherches | OK | `settings.png` |
| S6.12 · cantunsee.space | Séparateurs alignés, image non étirée | Cartes, images | OK | `settings-project.png`, `image-viewer.png` |
| S7.1 · uxtools.co | Tailles fixes et pas de 8 | Texte, espaces | à faire | Voir S1.106 et S1.122 |
| S7.2 · uxtools.co | Arrondi intérieur = extérieur moins l'écart | Choix groupés | OK | `inner_radius` |
| S7.3 · uxtools.co | Chaque effet a une raison | Toute la fenêtre | OK | Commentaires de `style.rs` |
| S7.4 · uxtools.co | Pas de texte inutile | Toute la fenêtre | OK | Relecture |
| S7.5 · uxtools.co | Chaque animation sert | Toute la fenêtre | OK | `motion.rs` |
| S7.6 · uxtools.co | Valeurs, puis usages, puis composants | `style.rs` | OK | Voir S1.141 |
| S7.7 · uxtools.co | Règles de couleur écrites | `style.rs` | OK | Commentaires |
| S7.8 · uxtools.co | Règles vérifiées seules | CI | OK | Clippy, format et tests de contraste ; pas l'échelle d'espacement |
| S7.9 · uxtools.co | On sait ce que l'agent voit et fait | Overview, étapes | OK | Contexte, étapes, changements |
| S7.10 · uxtools.co | L'autorisation reste à l'utilisateur | Autorisations | corrigé | Contournements de la liste blanche fermés (rapport 10.2) |
| S7.11 · uxtools.co | L'intention dans un document | Projet | OK | AGENTS.md modifiable dans Pier |
| S8.1 · uxmovement.com | Désactivé pâli | Boutons | OK | Autorisation avant son délai ; `narrow-conversation.png` |
| S8.2 · uxmovement.com | 4,5 et 3 | 13 thèmes | OK | Tests de contraste ; bords de champ : S11.3 |
| S8.3 · uxmovement.com | Ni noir ni blanc purs | Thèmes | OK | `look-*.png` |
| S8.4 · uxmovement.com | Aligné à gauche | Messages | OK | `markdown.rs` |
| S8.5 · uxmovement.com | Gras plutôt qu'italique | Texte | OK | `style::strong` |
| S8.6 · uxmovement.com | Peu d'options : boutons | Réglages | OK | `segmented` ou liste |
| S8.7 · uxmovement.com | Action à droite, annuler à gauche | Dialogues | OK | L'inverse de Microsoft (S13.19) ; le même ordre partout |
| S8.8 · uxmovement.com | Chevron à gauche du titre | Étapes de Pi | OK | `fold_header` |
| S8.9 · uxmovement.com | Menus au clic | Menus | OK | Sauf les conversations du rail replié, au survol |
| S8.10 · uxmovement.com | Choix marqué sans crier | Colonne | OK | `t.wash` |
| S8.11 · uxmovement.com | Groupes | Colonne, réglages | OK | Projets, trois groupes |
| S8.12 · uxmovement.com | Espace mesuré | Colonne | OK | 28 pt par ligne |
| S9 · sitepoint.com | Site sitepoint.com | — | non vérifié | Refusé (403, contrôle anti-robot) : rien n'a été lu |
| S10.1 · delightful-humane-design | Marche, fiable, tolérant | Toute la fenêtre | corrigé | Rapport 10.1 |
| S10.2 · delightful-humane-design | Discret | Toute la fenêtre | OK | Aucune question, aucune annonce |
| S10.3 · delightful-humane-design | Données privées et ouvertes | Fichiers | OK | Fichiers JSON locaux |
| S10.4 · delightful-humane-design | Dit l'usage des données | Diagnostics | OK | « Nothing leaves this computer. » |
| S10.5 · delightful-humane-design | Peu d'interruptions | Notifications | OK | Deux cas, à couper |
| S10.6 · delightful-humane-design | Raison d'un ordre | Conversations | OK | Par date |
| S10.7 · delightful-humane-design | L'utilisateur garde la main | Autorisations | corrigé | Demande visible partout, même sur Changes |
| S10.8 · delightful-humane-design | Privé par défaut | Journal | OK | `redact` (`diag.rs:256`) |
| S10.9 · delightful-humane-design | Chaque donnée est utile et protégée | Clés | à faire | Une clé de serveur MCP est en clair dans `mcp.json` (format de Pi) ; la fiche le dit |
| S10.10 · delightful-humane-design | L'erreur ne juge pas | Messages d'erreur | OK | Relecture |
| S11.1–S11.2 · webaim.org | 4,5 et 3 pour le texte | 13 thèmes | OK | Tests de contraste |
| S11.3 · webaim.org | 3 pour les bords utiles | Champs | à faire | Les champs se voient par leur fond, sous 3:1 ; le focus a son anneau |
| S11.4 · webaim.org | Niveau AAA | — | sans objet | La cible est AA |
| S11.5 · webaim.org | Ce qui compte comme grand texte | Titres | OK | Les titres (20 pt) sont vérifiés à 4,5 aussi |
| S11.6 · webaim.org | Transparence comptée | Texte sur image | OK | Test `text_reads_over_any_picture_in_every_look` |
| S11.7 · webaim.org | Liens par la couleur | Messages | à faire | Voir S2.89 |
| S11.8 · webaim.org | Mesurer à l'écran | — | non vérifié | Couleurs du code et captures ; pas l'écran réel |
| S12.1 · lawsofux.com | Moins de 400 ms | Toute la fenêtre | OK | `frame_cost` ; un fichier Rust de 5 000 lignes s'ouvre en 317 ms |
| S12.2 · lawsofux.com | Cibles faciles | Boutons | OK | Voir S2.93 |
| S12.3 · lawsofux.com | Peu de choix | Autorisation | OK | Trois, un seul plein |
| S12.4 · lawsofux.com | Comme les autres programmes | Raccourcis | OK | Ctrl+T, Ctrl+W, Ctrl+F, Ctrl+S |
| S12.5 · lawsofux.com | Proche = lié | Réglages | OK | `settings.png` |
| S12.6 · lawsofux.com | Un cadre fait un groupe | Cartes | OK | `style::card` |
| S12.7 · lawsofux.com | Ce qui se ressemble agit pareil | Toute la fenêtre | corrigé | Un × ferme toujours, une ligne s'ouvre toujours |
| S12.8 · lawsofux.com | Un seul élément ressort | Autorisation | OK | Voir S4.12 |
| S12.9 · lawsofux.com | Saisie souple | Dossiers, MCP | corrigé | `C:/x` et `C:\x` sont le même dossier (`recent::same`) |
| S12.10 · lawsofux.com | Peu de changements à la fois | Toute la fenêtre | OK | Une animation à la fois |
| S12.11 · lawsofux.com | Aide sur place | Réglages | OK | Voir S1.11 |
| S12.12 · lawsofux.com | Progrès clair | Updates | OK | Étape écrite |
| S13.1 · learn.microsoft.com | 8 entre deux boutons | Dialogues | OK | `item_spacing` |
| S13.2 · learn.microsoft.com | 12 entre une commande et son texte | Réglages | OK | 32 pt, plus large |
| S13.3 · learn.microsoft.com | 16 du bord au texte | Cartes | OK | `style::card` |
| S13.4 · learn.microsoft.com | Lignes à deux textes | Listes | OK | Body et Small |
| S13.5 · learn.microsoft.com | Tailles de Windows | Texte | à faire | 14 et 20 oui ; 11 et 11,5 non |
| S13.6 · learn.microsoft.com | Rien sous 12 | Texte | à faire | `MICRO` = 11 pt : style, à décider |
| S13.7 · learn.microsoft.com | Normal, demi-gras pour les titres | Texte | OK | `style::bold` |
| S13.8 · learn.microsoft.com | Majuscule au premier mot seulement | Textes | à faire | « PINNED » est en capitales : style, à décider |
| S13.9 · learn.microsoft.com | Police de Windows | Texte | OK | Segoe UI par défaut, au choix |
| S13.10 · learn.microsoft.com | 50 à 60 caractères par ligne | Messages | à faire | Voir S4.4 |
| S13.11 · learn.microsoft.com | Texte coupé avec « … » | Listes, diff | corrigé | Diff avec « … » et texte entier au survol ; les titres s'estompent (style de Pier) |
| S13.12 · learn.microsoft.com | Infobulle sur chaque icône | Icônes | OK | `icon_button` en exige une |
| S13.13 · learn.microsoft.com | Infobulle au clavier | Icônes | à faire | Voir S2.31 |
| S13.14 · learn.microsoft.com | Courte, jamais indispensable | Infobulles | OK | Relecture |
| S13.15 · learn.microsoft.com | Rien à cliquer dedans | Infobulles | OK | Texte et touches |
| S13.16 · learn.microsoft.com | La première ligne pose la question | Dialogues | OK | Voir S1.29 |
| S13.17 · learn.microsoft.com | Un choix sans risque | Dialogues | OK | « Keep it », « Cancel » |
| S13.18 · learn.microsoft.com | Réponses précises | Dialogues | OK | Voir S1.4 |
| S13.19 · learn.microsoft.com | Bouton sans risque à droite | Dialogues | sans objet | Pier suit l'autre usage (S8.7) ; changer serait une habitude |
| S13.20 · learn.microsoft.com | Erreur de champ sur place | Formulaires | OK | Pas de dialogue |
| S13.21 · learn.microsoft.com | L'usage courant hors des menus | Zone de saisie | OK | Mode, modèle, + |
| S13.22 · learn.microsoft.com | Clic droit sur textes et images | Conversation | non vérifié | Non essayé |
| S13.23 · learn.microsoft.com | Icônes utiles dans les menus | Menus | OK | `menu.rs` |
| S13.24 · learn.microsoft.com | Sous-menus au clavier | — | sans objet | Pas de sous-menu |
| S13.25 · learn.microsoft.com | Tout au clavier | Toute la fenêtre | corrigé | Reste l'ordre des projets (S2.66) |
| S13.26 · learn.microsoft.com | F6 entre les zones | Fenêtre | à faire | Absent ; proposé |
| S13.27 · learn.microsoft.com | Raccourcis visibles | Infobulles | OK | Touches dessinées |
| S13.28 · learn.microsoft.com | Focus de départ sans danger | Dialogues | à faire | Entrée confirme « Delete » (vers la Corbeille) |
| S13.29 · learn.microsoft.com | Un arrêt par groupe | Choix groupés | à faire | Un arrêt par option |
| S13.30 · learn.microsoft.com | Contour sur le focus | Toute la fenêtre | corrigé | Voir S1.116 |
| S13.31 · learn.microsoft.com | Échap annule, Début et Fin marchent | Listes | corrigé | Échap ne perd plus un brouillon ; Début et Fin non prévus dans les menus |
| S13.32 · learn.microsoft.com | Raccourcis de texte gardés | Champs | corrigé | Flèches du curseur, Ctrl+W dans un fichier |
| S13.33 · learn.microsoft.com | Raccourcis limités à leur zone | Changes | corrigé | Échap et Ctrl+W agissent sur la page ; test `the_changes_page_has_its_own_escape…` |
| S13.34 · learn.microsoft.com | Suit la taille de texte de Windows | Texte | à faire | Suit l'échelle de l'écran, pas ce réglage |
| S13.35 · learn.microsoft.com | Barre de titre de Windows | Fenêtre | à faire | Glisser et double-clic oui ; pas le menu système au clic droit |
| S13.36 · learn.microsoft.com | Barre différente quand inactive | Fenêtre | à faire | Pas de différence ; boutons toujours visibles |
| S13.37 · learn.microsoft.com | Mouvement court et constant | Toute la fenêtre | OK | 120 à 240 ms |
| S13.38 · learn.microsoft.com | Erreurs utiles | Erreurs | OK | Voir S1.59 |
| S13.39 · learn.microsoft.com | Point après une phrase, pas sur un bouton | Textes | OK | Relecture |
| S13.40 · learn.microsoft.com | Boutons de deux mots | Boutons | OK | « Check now », « Update all » |
