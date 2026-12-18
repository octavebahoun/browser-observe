# agent — boucle de décision sans IA (branche feat/boucle-decision)

`src/bin/agent/` est un second binaire du crate. Il parle au pont
browser-observe (TCP 127.0.0.1:8766, lignes JSON, jeton lu dans
`~/.local/share/browser-observe/token`, voir PROTOCOLE.md) et
exécute des **objectifs** écrits en JSON. Aucun modèle d'IA, aucune API
payante : uniquement des règles en Rust, toujours le même résultat pour
la même page.

    cargo build --release
    # Chrome/Chromium avec l'extension chargée et ./install.sh fait → pont sur :8766
    ./target/release/agent goals/wikipedia-recherche.json
    ./target/release/agent goals/*.json --shots captures/ --report rapport.json
    ./target/release/agent goals/hacker-news.json --trace     # chaque requête/réponse

Options :

| option | rôle |
|---|---|
| `--addr H:P` | adresse du pont (sinon `BROWSER_OBSERVE_ADDR`, sinon 127.0.0.1:8766) |
| `--report F.json` | rapport détaillé : objectifs, étapes, moyens essayés, durées |
| `--shots DIR` | capture PNG de l'onglet à la fin de chaque objectif (action `screenshot`) |
| `--trace` | affiche chaque échange JSON sur stderr |
| `--journal F` | écrit chaque échange JSON dans un fichier (pour un `tail -f`) |

Code de sortie 0 si tous les objectifs ont réussi, 1 sinon.
Dans toutes les chaînes d'un objectif, `${GOAL_DIR}` (dossier du fichier),
`${TS}` (horodatage du lancement) et `${VAR}` (variable d'environnement) sont remplacés.

## La boucle, pour chaque étape

1. **Observer** : `observe` (partie visible), puis `observe scope=full_page`
   si la cible n'y est pas, puis `find` côté pont. On réobserve toutes les
   250 ms jusqu'au délai (`timeout_ms`, 6 s par défaut ; élément désactivé :
   on attend qu'il devienne actif).
2. **Choisir la cible** (`matcher.rs`) : nom flou (identique 100, casse 90,
   accents/ponctuation 80, préfixe 60, contient 50, tous les mots 30), rôle
   avec alias (`textbox`/`searchbox`/`champ`, `button`/`bouton`…),
   `text`, `href`, `id`, `within` (un ancêtre dont le nom correspond :
   « le bouton Fermer *dans* Préférences »), `nth`, `exact`. Bonus : visible,
   dans la vue. Si rien ne correspond, les cibles de repli `alternates` sont essayées.
3. **Agir** avec le premier moyen de la liste, puis les suivants s'il échoue :

   | étape | moyens, dans l'ordre |
   |---|---|
   | click | dom (ref) → coords (`clickAt` au centre) → keyboard (focus + Entrée) |
   | hover | dom → coords |
   | fill | dom (`type`) → keys (`clear` + frappe touche par touche) |
   | select | dom (`select`, natif ou liste ARIA) → open_then_click (ouvrir, puis cliquer l'option) |
   | check | dom (`check`) → click |
   | drag | dom (`drag` ref → ref) → mouse (`dragAt` coordonnées) |
   | double_click, right_click, upload | dom |

   `strategies: ["coords"]` dans l'étape remplace l'ordre par défaut.
4. **Vérifier** : la condition `expect` de l'étape, sinon la vérification
   par défaut (fill : le champ contient le texte ; select : la valeur est
   l'option ; check : l'état coché ; drag : la page a changé ; click : le pont
   a accepté le clic, ou navigation détectée).
5. **Rejouer** : si tous les moyens échouent, la page est réobservée et le
   tour recommence (`retries`, 1 par défaut). `press` n'est jamais rejoué
   sans `retries` explicite (sinon touches en double).
6. **Imprévus** : quand la cible est introuvable, ou qu'un clic est refusé
   « élément recouvert » (bannière, modale), les gestionnaires `handlers`
   de l'objectif sont testés ; le premier dont la condition tient agit, puis
   l'étape reprend avec le même moyen. Un clic recouvert n'est jamais forcé
   aux coordonnées (il toucherait la surcouche).

## Format d'un objectif

```json
{
  "name": "Atelier : inscription complète",
  "timeout_ms": 6000, "retries": 1,
  "handlers": [
    {"label": "bannière cookies",
     "when": {"element": {"name": "Tout accepter", "role": "button"}},
     "do":   {"do": "click", "target": {"name": "Tout accepter", "role": "button"}}}
  ],
  "steps": [
    {"do": "goto", "url": "http://localhost:8810/"},
    {"do": "fill", "target": "Nom complet", "text": "Camille Martin"},
    {"do": "select", "target": {"name": "Pays", "role": "combobox"}, "option": "Sénégal"},
    {"do": "upload", "target": "Justificatif", "path": "${GOAL_DIR}/fichiers/justificatif.txt"},
    {"do": "click", "target": {"name": "Envoyer l'inscription"},
     "expect": {"text": "Inscription envoyée"}}
  ]
}
```

`when` d'un gestionnaire : `element` (cible présente), `text`, `url` (toutes doivent tenir).

## Étapes

| `do` | champs | effet |
|---|---|---|
| goto | url | ouvrir l'adresse, attendre le chargement |
| back / forward / reload | — | historique, attendre le chargement |
| click / double_click / right_click / hover | target | gestes souris réels (ref, sinon coordonnées) |
| fill | target, text | remplir un champ |
| press | key, repeat, target? | touche (« Enter », « Control+a »…) |
| select | target, option | liste native ou ARIA (combobox, listbox, menu) |
| check | target, value? (true/false) | case/interrupteur à l'état voulu |
| scroll | to (top/bottom), target?, dy? | défiler la page ou amener un élément à l'écran |
| drag | target, to | glisser-déposer ref → ref |
| upload | target, path | joindre un fichier local à un `input type=file` |
| wait | conditions `expect`, ou ms | attendre une condition / une durée |
| tab | op (open/switch/close/list), url?, index? | onglets |
| extract | target ou selector, max? | lire un tableau / une liste, rangées dans le rapport |
| assert_extract | idem + min_rows, contains, row | extraire et vérifier |
| assert_text | contains / no_text, target? | texte de la page (iframes, Shadow DOM compris) ou d'un élément |
| assert_url | contains / equals | adresse de l'onglet |
| screenshot | path | capture PNG de l'onglet |

Champs communs : `label` (texte du rapport), `timeout_ms`, `retries`,
`optional` (un échec n'empêche pas la réussite de l'objectif),
`expect`, `alternates`, `strategies`, `verify_ms`.

## Conditions `expect` (et `wait`)

Toutes doivent tenir ; réévaluées jusqu'au délai, aucune heuristique cachée.

| clé | tient si |
|---|---|
| url | l'adresse contient la chaîne |
| title | le titre contient la chaîne |
| text / no_text | la page contient / ne contient plus le texte |
| element / gone | une cible (même format que `target`) est présente / absente |
| count | `{"target": …, "min": n, "max": m}` nombre de correspondances |
| tab_count | nombre d'onglets de la fenêtre |
| value | `{"target": …, "equals"/"contains": …}` valeur d'un champ |
| change | la partie visible de la page a changé |

## Objectifs fournis (`goals/`)

| fichier | site | ce qu'il fait |
|---|---|---|
| wikipedia-recherche | fr.wikipedia.org | cherche « Rust (langage) », lit l'infobox (ligne Paradigmes), ouvre la section Histoire, revient |
| hacker-news | news.ycombinator.com | passe aux nouveautés (« new »), défile, page suivante (« More »), retour |
| httpbin-commande | httpbin.org/forms/post | remplit une commande de pizza (radios, cases, heure), vérifie la réponse du serveur |
| atelier-inscription | atelier local | formulaire complet : liste ARIA personnalisée, date, curseur, fichier joint ; bannière cookies |
| atelier-outils | atelier local | modale, menu ARIA, contenu chargé plus tard, survol, double clic, clic droit, iframe, Shadow DOM |
| atelier-tableau-taches | atelier local | extraction de tableau, glisser-déposer de tâches |
| atelier-onglets-navigation | atelier local | onglets, navigation SPA (pushState), précédent/suivant |

L'« atelier » (`goals/atelier/`) est une page de test locale riche ; la
servir avec `python3 -m http.server 8810 -d goals/atelier` (et
`goals/atelier-externe` sur 8811 pour l'iframe d'une autre origine).

## Résultats (Chrome for Testing 156, Linux, 17/12/2026)

    Bilan : 7/7 objectifs réussis en 20.8 s

75 étapes, toutes réussies en un seul passage (rapport :
`--report`). Deux imprévus rattrapés par les gestionnaires : la bannière
cookies (fermée avant de chercher la cible) et la fenêtre de préférences
restée ouverte, qui recouvrait le menu « Actions » (clic refusé
« recouvert », fenêtre fermée, même moyen rejoué avec succès).

Tests : `cargo test` → 26 tests du pont + 14 tests de l'agent ;
`cargo clippy --all-targets` sans avertissement ; `cargo fmt --check` propre.

## Limites

- Les objectifs décrivent les étapes ; l'agent ne planifie pas. Il choisit
  la cible, le moyen d'agir, vérifie et rattrape les imprévus déclarés.
- Le nom flou peut choisir le mauvais élément sur une page ambiguë :
  préciser `role`, `within` ou `nth`.
- Sites réels : leur contenu change (Hacker News, Wikipédia) ; les
  objectifs vérifient des faits stables (structure, mots-clés), pas des titres précis.
- Pas de captcha, pas de connexion à un compte, pas d'iframe d'une autre
  origine (le pont ne lit que le texte de remplacement).
- La vérification par défaut d'un clic est indulgente (clic accepté par la
  page) : mettre un `expect` dès que l'effet compte.
