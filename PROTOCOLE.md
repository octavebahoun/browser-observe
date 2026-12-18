# browser-observe — protocole (branche feat/outil-navigateur)

Serveur local : TCP `127.0.0.1:8766` (`BROWSER_OBSERVE_ADDR` pour changer ;
8765 reste à desktop-observe, les deux tournent côte à côte).
Une requête JSON **sur une seule ligne** → une réponse JSON sur une ligne.
Plusieurs requêtes possibles sur la même connexion.

**Sécurité — jeton obligatoire.** La première ligne de chaque connexion doit
être `{"type":"auth","token":"…"}` → `{"type":"auth","ok":true}`. Le jeton
(64 caractères hex) est tiré au hasard à chaque démarrage du pont et écrit
dans `~/.local/share/browser-observe/token` (fichier 0600, dossier 0700 ;
`BROWSER_OBSERVE_TOKEN_FILE` pour changer). Relire le fichier à chaque
connexion. Mauvais jeton, requête HTTP (un `fetch()` lancé par un site web
vers 127.0.0.1) ou ligne JSON invalide : réponse d'erreur et connexion fermée,
rien n'est exécuté.

    T=$(cat ~/.local/share/browser-observe/token)
    printf '%s\n' "{\"type\":\"auth\",\"token\":\"$T\"}" '{"type":"ping"}' | nc -q1 127.0.0.1 8766

## Qui ouvre le port

```
client TCP ──ligne JSON──▶ hôte Rust ──Native Messaging──▶ service worker ──▶ chrome.tabs
 (agent)   ◀──ligne JSON── (router.rs)◀──cmd_result──────  (background.js)  └▶ content scripts
```

- Le service worker (`extension/background.js`) ouvre au démarrage un port
  `chrome.runtime.connectNative("com.octave.browser_observe")` et envoie
  `{"type":"bridge_hello"}`. Chrome lance l'hôte ; cette première trame le
  fait passer en mode pont : il ouvre le serveur TCP et relaie.
- L'hôte envoie au worker `{"type":"cmd","id":N,"cmd":{…}}` et attend
  `{"type":"cmd_result","id":N,"result":{…}}`. Toute la logique (catalogue
  d'actions, validation, arbre observe, find, lecture de fichier, écriture des
  captures) est en Rust ; le worker exécute.
- Garder le worker éveillé : un port natif ouvert le maintient, l'hôte envoie
  en plus `{"type":"keepalive"}` toutes les 20 s, et une alarme (30 s)
  reconnecte le port si Chrome l'a coupé. Hôte tué → reconnexion en 1 s, puis
  attente doublée jusqu'à 30 s.
- Port déjà pris (autre instance) : l'hôte réessaie toutes les 3 s au lieu de
  quitter, et le signale au worker (`bridge_status`).
- Le popup ne change pas : il garde `sendNativeMessage`, qui lance un hôte
  à part en mode « une requête, une réponse » ; cet hôte n'ouvre aucun port.
- Gros contenus hôte → Chrome (plafond Chrome : 1 Mo par message) : les
  fichiers joints partent en morceaux de 512 Ko (`{"type":"blob",…}`).

## Requêtes

| type | rôle |
|---|---|
| `auth` | première ligne obligatoire : `{"type":"auth","token":"…"}` → `{"type":"auth","ok":true}` |
| `ping` | test de vie → `{"type":"pong","server":"browser-observe"}` |
| `observe` | arbre texte de l'onglet actif (`scope` : `viewport` par défaut, `full_page`) ; `since_snapshot_id` : seulement les changements |
| `act` | une action (`"action":"click"`…) |
| `find`, `click`, `goto`… | raccourci : `{"type":"click","ref":"e3"}` = `{"type":"act","action":"click","ref":"e3"}` |
| `read_file` | lit un fichier local (base64), comme pour le popup |

Noms d'action tolérants : `double_click`, `list-tabs`, `DoubleClick` →
`doubleClick`, `listTabs`. Alias : `type`→`fill`, `drag`→`dragAndDrop`,
`navigate`→`goto`, `upload`→`uploadFile`, `wait`→`waitFor`, `tabs`→`listTabs`.
Champ `tabId` facultatif partout : sinon l'onglet actif de la dernière fenêtre.
Un champ obligatoire manquant est refusé par l'hôte avant d'aller au navigateur.

## observe

    {"type":"observe"}
    {"type":"observe","scope":"full_page"}

    {"type":"observe_result","ok":true,"scope":"viewport","snapshot_id":"s1a2b3",
     "url":"http://localhost:8810/","title":"Atelier — accueil",
     "viewport":{"width":1248,"height":975,"scrollY":0,"scrollHeight":3210,"progress":0.0,
                 "canScrollUp":false,"canScrollDown":true},
     "refCount":40,"truncated":false,
     "tab":{"id":1484070122,"index":0,"url":"…","title":"…","active":true,"status":"complete"},
     "elements":[{"ref":"e10","role":"form","id":"form","children":[
        {"ref":"e11","role":"textbox","id":"nom","name":"Nom complet","value":"Alice","disabled":false},
        {"ref":"e13","role":"combobox","id":"pays","name":"Pays","value":"Choisir un pays","disabled":false},
        {"ref":"e15","role":"checkbox","id":"cgu","name":"J'accepte les conditions","states":{"checked":true}},
        {"ref":"e19","role":"file","id":"fichier","name":"Justificatif"}]}]}

- Format v3 inchangé (voir README) ; ajouts : `value` (valeur d'un champ,
  jamais celle d'un mot de passe), `name` sur les conteneurs nommés
  (`aria-label`), rôle `file` pour `input type=file`, rôle `group` pour un
  `div` nommé sans rôle (zone de dépôt, panneau), `tab` (onglet observé).
- Nom accessible : `aria-label`, `aria-labelledby`, `<label>` (sans le texte
  des options), texte visible, puis placeholder / alt / title.
- **Refs stables** : un élément garde sa ref tant qu'il reste dans la page
  (`find` puis `find`, `observe` puis `act`). Une navigation repart de zéro.
- **Shadow DOM ouvert** et **iframes de même origine** : parcourus, leurs
  éléments ont des refs comme les autres. Une iframe d'une autre origine
  apparaît avec un texte `[iframe d'une autre origine (hôte) : contenu inaccessible]`.
- Avant le snapshot, l'onglet doit être chargé et les content scripts prêts
  (réinjectés si besoin) : pas de « Receiving end does not exist ».

## observe différentiel : `since_snapshot_id` (branche feat/observe-differentiel)

    {"type":"observe","scope":"full_page","since_snapshot_id":"sudbex2"}

Chaque `observe` (avec ou sans `since_snapshot_id`) est mis en cache dans
l'hôte Rust (`src/diff.rs`, 32 derniers snapshots, LRU), aplati et indexé par
identifiant stable. Avec `since_snapshot_id`, l'hôte renvoie seulement ce qui
a changé depuis ce snapshot. Sans le champ, la réponse est le complet habituel
(`"mode":"full"` en plus) : rien ne change pour les clients existants.

Identité et identifiants (nouveaux champs, tous rétrocompatibles) :

- `ref` (`e1, e2…`) : interactifs et conteneurs, inchangé (cibles d'action).
- `tid` (`t1, t2…`) : nœuds textuels (titres, paragraphes, textes). Stable
  tant que l'élément reste dans la page (WeakMap `__boTids` à part, jamais dans
  `__boRefs` : ce n'est pas une cible d'action, `refCount` ne le compte pas).
- `doc_id` : tiré une fois au chargement du content script. Rechargement,
  navigation, `goto` vers la même URL ou retour arrière : nouveau `doc_id`.
- `tab_id` : posé par le service worker (`chrome.tabs`) ; présent dans chaque
  `observe_result`.
- Nœud sans `ref` ni `tid` (texte d'iframe d'une autre origine) : clé
  structurelle `key` = parent/rôle+rang.

Réponse diff (vraie réponse, ouverture de la modale de l'atelier) :

    {"type":"observe_result","ok":true,"mode":"diff","scope":"full_page",
     "snapshot_id":"s3tww1a","base_snapshot_id":"sudbex2",
     "tab_id":274143309,"doc_id":"dmxrka36xgj8for","unchanged":false,
     "added":[{"ref":"e47","role":"dialog","id":"modal","name":"Préférences","disabled":false,
               "parent":null,"index":2,"children":[
        {"tid":"t40","role":"heading","level":3,"text":"Préférences"},
        {"ref":"e48","role":"checkbox","id":"dark","name":"Thème sombre","disabled":false},
        {"ref":"e49","role":"button","id":"close-modal","name":"Fermer","disabled":false}]}],
     "diff_stats":{"diff_us":87,"added_count":4,"modified_count":0,"removed_count":0,
                   "full_bytes":6308,"diff_bytes":627}}

- `added` : sous-arbres apparus, avec `parent` (ref/tid du parent, `null` à la
  racine) et `index` (rang parmi les enfants du parent). Un nœud existant déplacé
  dans un nouveau conteneur n'est pas répété : il est dans `modified` avec `parent`.
- `modified` : identifiant + champs changés seulement
  (`{"ref":"e12","value":"alice@"}`, `{"tid":"t2","text":"…"}`) ; un champ disparu
  vaut `null` (`"states":null`, `"partiallyVisible":null`).
- `removed` : identifiants disparus (`["e47","e48","t40"]`).
- `url`, `title`, `viewport` : présents seulement s'ils ont changé.
  Listes vides omises.
- `unchanged:true` : rien n'a bougé (ni nœud, ni url, titre, viewport).
- Enchaîner : passer le `snapshot_id` de la dernière réponse (diff ou complet).

Repli automatique vers un complet (`"mode":"full"`, `fallback_reason`,
`base_snapshot_id`), le client n'est jamais désynchronisé :

| fallback_reason | quand |
|---|---|
| `unknown_snapshot` | id absent du cache (inconnu ou évincé) |
| `tab_changed` | la base vient d'un autre onglet |
| `document_changed` | autre `doc_id` : reload, navigation, même URL rechargée, back |
| `scope_changed` | `viewport` ↔ `full_page` |
| `diff_too_large` | diff sérialisé ≥ complet sérialisé : le diff ne coûte jamais plus |

Le diff ne fait pas gagner de temps : la page collecte toujours tout (le diff
est calculé dans l'hôte, entre deux snapshots complets). Il fait gagner des tokens.

### Mesures réelles (17/12/2026, Chrome for Testing, `tiktoken o200k_base` sur la réponse exacte)

Script : `browser-observe-tests/diff/diff_live.py` (résultats `live-results.json`).
Latence = aller-retour TCP côté client ; `diff_us` = calcul du diff en Rust (release).

| scénario | complet | diff | diff_us | aller-retour diff / complet |
|---|---|---|---|---|
| atelier : ouvrir la modale (+4 nœuds) | 1 854 tk | 201 tk | 87 µs | 7,4 / 5,1 ms |
| atelier : cocher « Thème sombre » | 1 861 tk | 112 tk | 54 µs | 7,3 / 4,4 ms |
| atelier : fermer la modale (−4) | 1 763 tk | 113 tk | 47 µs | 6,2 / 4,5 ms |
| atelier : formulaire, 8 étapes (fill, select, cases, radio, envoi) | 1 766–1 812 tk | 108–165 tk | 49–254 µs | ~6,3 / ~4,7 ms |
| atelier : page inchangée (20 fois) | 1 811–1 814 tk | 93–97 tk | 43 µs (méd.) | 4,25 / 4,18 ms (méd.) |
| Wikipédia « Tour Eiffel » inchangée, viewport | 4 573 tk | 97 tk | 87 µs | 75 / 75 ms |
| Wikipédia inchangée, full_page | 18 807 tk | 101 tk | 343 µs | 92 / 78 ms |
| Wikipédia défilement 900 px, full_page | 18 843 tk | 256 tk | 401 µs | 90 / 81 ms |
| Wikipédia défilement 300 px, viewport (+28 −50) | 4 105 tk | 1 383 tk | 152 µs | 95 / 73 ms |
| Wikipédia défilement 900 px, viewport (+84 −72) | 4 296 tk | 3 641 tk | 245 µs | 75 / 69 ms |
| Hacker News inchangé, full_page | 7 898 tk | 94 tk | 154 µs | 16 / 15 ms |
| Hacker News fil de commentaires replié, full_page (+405 −405) | 15 024 tk | 13 600 tk | 916 µs | 101 / 91 ms |

- Calcul du diff en Rust : médiane 58 µs, 90 % sous 245 µs, max 916 µs (40 diffs).
- Aller-retour : identique au complet. L'écart du tableau vient de l'ordre des
  appels (le premier observe après une action est ~2 ms plus lent, quel que soit
  le mode) : complet en premier 6,37 ms puis diff 4,05 ms ; diff en premier
  5,74 ms puis complet 4,20 ms (médianes sur 10 actions, `ordre-inverse.log`).
- Hacker News replié : les 32 commentaires masqués sortent, et autant de
  commentaires plus bas entrent sous le plafond de 500 nœuds : vrai diff, gain faible.
- Coût des nouveaux champs sur le complet (`tid`, `doc_id`, `tab_id`, `mode`) :
  +213 tk sur l'atelier (1 641 → 1 854, +13 %), +730 tk sur Wikipédia full_page
  (18 077 → 18 807, +4 %), +434 tk sur Hacker News (7 464 → 7 898, +6 %).
- Replis vérifiés en vrai : snapshot inconnu, portée changée, reload, `goto` même
  URL, lien vers page2.html, retour arrière (Chrome redonne un nouveau document :
  `document_changed`), nouvel onglet et retour à l'onglet 1 avec la base de
  l'onglet 2 (`tab_changed`) ; l'onglet 1 avec sa propre base repart en diff
  (`unchanged:true`). `diff_too_large` : couvert par les tests unitaires (pas
  déclenché sur ces pages).

## Actions (`{"type":"act","action":…}`)

Les 27 actions du popup, plus 8 ajoutées en usage réel (★).

### Page (DOM, par ref)

    {"type":"act","action":"click","ref":"e20"}
    {"type":"act","action":"click","ref":"e20","force":true}
    {"type":"act","action":"doubleClick","ref":"e28"}
    {"type":"act","action":"rightClick","ref":"e29"}
    {"type":"act","action":"hover","ref":"e27"}
    {"type":"act","action":"fill","ref":"e11","text":"Alice Martin"}
    {"type":"act","action":"fill","ref":"e11","text":" (suite)","append":true}
    {"type":"act","action":"clear","ref":"e12"}                       ★
    {"type":"act","action":"focus","ref":"e12"}                       ★
    {"type":"act","action":"blur","ref":"e12"}                        ★
    {"type":"act","action":"press","key":"Enter","ref":"e12"}
    {"type":"act","action":"press","key":"Control+a"}
    {"type":"act","action":"select","ref":"e14","text":"Pro"}         // select natif
    {"type":"act","action":"select","ref":"e13","text":"sénégal"}     // combobox ARIA
    {"type":"act","action":"select","ref":"e24","text":"Archiver"}    // bouton de menu
    {"type":"act","action":"check","ref":"e15"}
    {"type":"act","action":"check","ref":"e15","checked":false}
    {"type":"act","action":"scroll","dy":600}
    {"type":"act","action":"scroll","to":"bottom"}
    {"type":"act","action":"scroll","ref":"e37"}
    {"type":"act","action":"scroll","ref":"e50","dy":300}             // dans un conteneur
    {"type":"act","action":"dragAndDrop","ref":"e35","targetRef":"e37"}
    {"type":"act","action":"uploadFile","ref":"e19","path":"/home/moi/justificatif.pdf"}
    {"type":"act","action":"waitFor","ref":"e40","state":"visible","timeout":5000}
    {"type":"act","action":"waitFor","selector":"#tooltip","state":"hidden"}
    {"type":"act","action":"waitFor","text":"Facture 2026-077"}       // texte de la page (+ iframes, Shadow DOM)
    {"type":"act","action":"waitFor","name":"Tout accepter"}          // élément par nom
    {"type":"act","action":"getText","ref":"e21"}
    {"type":"act","action":"getText","selector":"#resultat"}
    {"type":"act","action":"getText","max":20000}                      // texte de la page (+ iframes, Shadow DOM)
    {"type":"act","action":"getAttribute","ref":"e5","name":"href"}
    {"type":"act","action":"find","role":"button","name":"envoyer"}
    {"type":"act","action":"extract","ref":"e31"}
    {"type":"act","action":"extract","selector":".infobox","max":10}
    {"type":"act","action":"rect","ref":"e76"}                        ★
    {"type":"act","action":"clickAt","x":391,"y":848}
    {"type":"act","action":"moveTo","x":10,"y":10}
    {"type":"act","action":"listFrames"}                              ★

- **Gestes souris** (`click`, `doubleClick`, `rightClick`, `dragAndDrop`) :
  l'élément est ramené en vue, puis la séquence d'une vraie souris est envoyée
  au centre (pointerover/move/down, mousedown, focus, pointerup, mouseup, click).
  **Refus** si un autre élément reçoit le point (bannière cookies, modale) :
  `{"ok":false,"error":"élément recouvert par div#cookie-banner « … »","obscuredBy":"…"}`.
  `"force":true` passe outre. Un `<label>` qui recouvre son champ ne compte pas.
- **Après un geste qui peut naviguer** (click, press, doubleClick, clickAt,
  select, check), le worker attend la nouvelle page et l'indique :
  `{"ok":true,"navigated":true,"url":"…","title":"…"}` (ancre et pushState compris).
- `fill` : setter natif + `input` + `change` (React/Vue voient la valeur),
  renvoie `value`. Refusé pour un champ fichier (→ `uploadFile`) ou un select (→ `select`).
- `press` : keydown/keypress/keyup **et l'effet par défaut** qu'un événement
  synthétique ne produit pas : Entrée soumet le formulaire (`requestSubmit`)
  ou active un bouton/lien ; Espace coche/active ; Tab / Shift+Tab déplace le
  focus ; un caractère s'ajoute au champ focalisé ; Backspace efface ;
  Control+a sélectionne ; flèches dans un select natif. Réponse : `effect`
  (`submit`, `click`, `focus`, `type`…) et `focused` après Tab. Alias :
  `Space`, `Esc`, `Return`, `Up/Down/Left/Right`. Focus suivi dans les
  iframes et shadow roots.
- `select` : select natif par `value`, `text` (exact puis contient) ou
  `index` ; sinon **liste personnalisée** : ouvre le combobox / bouton de
  menu, attend les options (`role=option|menuitem|treeitem`, via
  `aria-controls`/`aria-owns` ou à l'écran), choisit (valeur `data-value`,
  texte exact, préfixe, contient) et clique. Échec : la liste des options vues.
- `check` : case/radio natifs, rôles `checkbox`, `radio`, `switch`,
  `menuitemcheckbox` ; idempotent.
- `uploadFile` : l'hôte lit le fichier (10 Mo max), l'envoie en morceaux, la
  page le joint au champ (`input` + `change`).
- `dragAndDrop` : événements HTML5 si la source est `draggable`, sinon
  pointer/mouse (bibliothèques à la souris) ; `"mode":"html5"|"mouse"` pour forcer.
- `find` : **filtré en Rust** sur un snapshot complet : `role` (implicite
  compris ; synonymes `textbox`≈`searchbox`, `combobox`≈`listbox`≈`select`,
  `checkbox`≈`switch`…), `name` et `text` sans casse ni accents, `tag`,
  `id`, `href`, `limit` (50). Renvoie `count` (total), `returned`,
  `elements` avec refs, `value`, `states`, `inViewport`.
- `extract` : `table`, `role=table|grid` (lignes `role=row`), `ul/ol`,
  `role=list|listbox`, `dl` (paires) ; un conteneur quelconque → le premier
  tableau ou la première liste dedans ; `max` lignes (500).
- `getText` d'un champ renvoie aussi `value` (et `checked`). Sans ref ni
  sélecteur : texte de toute la page, iframes de même origine et Shadow DOM
  ouverts compris (`max` caractères, 20 000 par défaut ; `length`, `truncated`).
  `waitFor` avec seulement `text` cherche dans ce même texte.
- ★ `rect` : coordonnées à la demande pour le clic de secours, en pixels CSS
  du viewport (frames comprises) : `x, y, width, height, cx, cy, inViewport`.
  L'élément est d'abord ramené en vue (`"scroll":false` pour l'éviter).
- `clickAt` / `moveTo` : pixels CSS du viewport ; traversent les iframes de
  même origine et les shadow roots ; réponse `target` (élément touché).
- ★ `listFrames` : iframes de la page, `sameOrigin`, `src`, `title`.


## Curseur visible de l'agent

Le même petit curseur rose que desktop-observe (`extension/content/marker.js`,
port en canvas de `src/marker/art.rs` et `scene.rs` de desktop-observe).
Avant chaque action ciblée, il glisse jusqu'à l'élément, puis l'action part
(environ 0,2 s de trajet). Il ne prend aucun clic, n'apparaît pas dans
`observe` et ne bouge pas la vraie souris.

| effet | actions |
|---|---|
| glisse en semant des étoiles, puis cœurs et anneau | click, doubleClick, rightClick, clickAt, check, select, uploadFile, dragAndDrop (source puis cible) |
| bulle « … » | fill, press, clear |
| glisse seulement (sans faire défiler pour une lecture) | hover, moveTo, focus, blur, getText, getAttribute, extract, rect, scroll par ref |
| yeux fermés, « zz » | rien depuis 8 s (disparaît après 60 s) |

Désactiver : `"marker":false` dans une requête, ou `BROWSER_OBSERVE_MARKER=0`
dans l'environnement de l'hôte pour tout le pont.

### Onglet (chrome.tabs, dans le service worker)

    {"type":"act","action":"goto","url":"fr.wikipedia.org"}          // https:// ajouté
    {"type":"act","action":"back"}
    {"type":"act","action":"forward"}
    {"type":"act","action":"reload","bypassCache":true}
    {"type":"act","action":"openTab","url":"https://example.com"}
    {"type":"act","action":"listTabs"}
    {"type":"act","action":"switchTab","index":0}                    // ou tabId, url, title
    {"type":"act","action":"closeTab"}                               // onglet courant, ou tabId…
    {"type":"act","action":"screenshot","path":"/tmp/capture.png"}
    {"type":"act","action":"getUrl"}                                  ★
    {"type":"act","action":"getTitle"}                                ★
    {"type":"act","action":"waitForUrl","url":"/merci","timeout":10000} ★

- `goto`, `back`, `forward`, `reload`, `openTab` **attendent la fin du
  chargement** puis vérifient les content scripts (`"content":true`). Une
  navigation dans le même document (ancre, pushState) est finie après 700 ms
  sans chargement (`"sameDocument":true`).
- `back` / `forward` passent par `history.go` dans la page :
  `chrome.tabs.goBack` saute les entrées créées sans geste utilisateur
  (pushState, clics synthétiques) et répond « pas de page » à tort. Plus
  d'historique : `{"ok":false,"error":"pas de page précédente"}`.
- `screenshot` : PNG de l'onglet visible (activé d'abord si besoin) ; avec
  `path`, l'hôte écrit le fichier et renvoie `path`, `bytes` ; sans
  `path`, `data_base64`.
- `listTabs` : `id, index, windowId, url, title, active, status, current`.

Chaque réponse est `{"type":"act_result","ok":…,"action":…}`, avec
`error` en cas d'échec.

## Résultats des tests (17 décembre 2026, Chromium 1248 sur Xvfb, profil temporaire)

`/workspace/orelia-dev/browser-observe-tests/verif_outil.py`, un seul passage,
**107/107 étapes réussies**, les 35 actions + observe utilisées.

| site | étapes | contenu |
|---|---|---|
| atelier local (`localhost:8810`) | 79/79 | bannière cookies (clic refusé puis accepté), modale, formulaire contrôlé, validation email, Entrée qui soumet, frappe touche à touche, combobox ARIA, select natif, cases native et ARIA, radio, fichier joint relu par la page, menu ARIA, contenu chargé plus tard, tooltip au survol, double-clic, menu contextuel, clic aux coordonnées, tableau, glisser-déposer, iframe même origine (fill + clic), iframe autre origine signalée, Shadow DOM (fill + clic), bouton hors écran, SPA ancre et pushState + back/forward, back sur vraie page, reload puis find immédiat, 2 onglets, capture |
| fr.wikipedia.org | 9/9 | recherche « Rust (langage) » + Entrée → article, observe, section Histoire, infobox extraite, intro lue, survol, capture |
| news.ycombinator.com | 5/5 | observe full_page, « new », défilement, « More » → page 2 |
| httpbin.org/forms/post | 7/7 | nom, radio, case, textarea, envoi, réponse du serveur relue |
| html.duckduckgo.com | 4/4 | recherche + Entrée, liens de résultats |
| example.com | 3/3 | clic du lien → iana.org, back |

Aussi vérifié : hôte tué → reconnexion du worker et nouveau pont en moins
de 3 s ; pont toujours servi après 40 s d'inactivité ; mode popup
(observe, read_file) inchangé.

## Limites connues

- Événements synthétiques (`isTrusted=false`) : un site qui les refuse,
  le `:hover` CSS, le menu contextuel natif et les raccourcis du navigateur
  (Ctrl+T…) demandent une vraie souris / un vrai clavier (desktop-observe).
- Iframes d'une autre origine : signalées, pas parcourues.
- Shadow DOM fermé : invisible. Canvas : seulement `clickAt`.
- `dragAndDrop` : pas de fichiers glissés depuis le système.
- Dialogues JS natifs (`alert`, `confirm`) : non gérés.
- Pages internes (`chrome://`, Web Store) : DOM inaccessible aux extensions.
- Testé sous X11 (Xvfb) avec Chromium ; Wayland non testé (l'extension ne
  dépend pas du serveur d'affichage).
