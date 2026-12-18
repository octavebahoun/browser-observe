# browser-observe

Playwright-like pour le navigateur, sans captures d'écran : l'extension
expose le DOM en arbre texte (observe), un hôte natif Rust fait la logique,
et le JS ne fait que relayer. Même architecture que desktop-observe.

## Architecture (modulaire)

```
                    ┌─ popup ──sendNativeMessage──▶ hôte Rust (une requête)
page web ─content.js┤
                    └─ service worker ─connectNative─▶ hôte Rust (pont) ◀─TCP 127.0.0.1:8766─ agent
                       background.js                    router.rs, server.rs, bridge.rs
```

- `extension/content/names.js` : nom accessible, texte, valeur d'un champ,
  états ARIA d'un élément. Aucune collecte.
- `extension/content/collect.js` : collecte les candidats visibles
  (interactifs, titres, paragraphes, conteneurs, textes), Shadow DOM ouverts
  et iframes de même origine compris, calcule les parents, les drapeaux
  viewport et les refs `e1, e2…` (stables tant que l'élément reste dans la page).
  Aucune coordonnée n'est envoyée.
- `extension/content/act.js`, `act_extra.js` : exécution des actions par ref.
- `extension/content.js` : colle, répond au popup et au service worker.
- `extension/background.js` : service worker, port natif permanent,
  reconnexion ; `background/tabs.js` (navigation avec attente, onglets,
  capture) ; `background/page.js` (content scripts prêts ou réinjectés,
  attente après un clic qui navigue).
- `src/main.rs` : choix du mode (popup ou pont). `framing.rs` : Native
  Messaging. `protocol.rs` : formes JSON. `roles.rs` : classification et
  rôles implicites. `observe.rs` : arbre, élagage, scopes, plafond 500.
  `find.rs` : recherche (rôles, sans accents). `actions.rs` : catalogue,
  validation, délais. `router.rs` : requêtes TCP. `server.rs` : serveur
  lignes JSON. `bridge.rs` : commandes numérotées vers le worker.
  `files.rs`, `base64.rs`, `config.rs` (adresse d'écoute).

## Format observe

```json
{
  "type": "observe_result", "ok": true,
  "scope": "viewport" | "full_page",
  "snapshot_id": "s…", "url": "…", "title": "…",
  "viewport": {"width":…,"height":…,"scrollY":…,"scrollHeight":…,
               "progress":…,"canScrollUp":…,"canScrollDown":…},
  "refCount": N,
  "elements": [ { "ref"?, "id"?, "role",
                  "name"?    (interactifs),
                  "href"?    (liens),
                  "text"?    (titres, paragraphes, textes),
                  "level"?   (titres),
                  "disabled"? "states"? (interactifs),
                  "partiallyVisible"?,
                  "children"? […nœuds…] } ],
  "truncated": false
}
```

- `ref` seulement sur les interactifs et les conteneurs ; les refs sont
  valables pour le snapshot courant seulement (reconstruites à chaque
  observe, comme les `snapshot_id`).
- Scope `viewport` (défaut) : seuls les éléments à l'écran (et la section
  qui commence en bas, marquée `partiallyVisible`). Scope `full_page` :
  toute la page. Le popup choisit la zone.
- Les coordonnées ne sont calculées qu'à la demande, pour un clic de
  secours ; le clic principal se fera dans le DOM via les refs.

## Pont TCP (piloter Chrome depuis un programme)

Dès que l'extension est chargée, son service worker lance l'hôte, qui écoute
sur `127.0.0.1:8766` (une requête JSON par ligne). Détail complet des requêtes
et des 35 actions : [PROTOCOLE.md](PROTOCOLE.md).

Chaque connexion commence par le jeton lu dans
`~/.local/share/browser-observe/token` (sinon elle est fermée) :

    T=$(cat ~/.local/share/browser-observe/token)
    printf '%s\n' "{\"type\":\"auth\",\"token\":\"$T\"}" '{"type":"ping"}' | nc -q1 127.0.0.1 8766
    printf '%s\n' "{\"type\":\"auth\",\"token\":\"$T\"}" '{"type":"goto","url":"fr.wikipedia.org"}' '{"type":"observe"}' | nc -q3 127.0.0.1 8766

## Installation

1. `chrome://extensions` → activer le « Mode développeur » →
   « Charger l'extension non empaquetée » → choisir le dossier `extension/`.
2. Copier l'ID affiché sur la carte de l'extension.
3. `./install.sh <ID-extension> [adresse]` (compile en release, écrit les
   manifestes d'hôte natif pour Chrome et Chromium ; adresse du pont
   facultative, 127.0.0.1:8766 par défaut).
4. Recharger l'extension, ouvrir une page web, cliquer l'icône :
   le popup affiche le JSON observe. Choisir « Écran visible » ou
   « Page complète » dans le menu du popup.

Après une mise à jour du code de l'extension, cliquer « Recharger » sur sa
carte dans `chrome://extensions` : Chrome garde sinon l'ancien service worker.

## Protocole (Native Messaging : longueur LE 4 octets + JSON)

- Popup : `{"type":"observe","page":{…snapshot de content.js…}}`,
  `{"type":"read_file","path":"…"}`.
- Pont : première trame `{"type":"bridge_hello"}`, puis commandes
  `{"type":"cmd","id":N,"cmd":{…}}` ↔ `{"type":"cmd_result","id":N,"result":{…}}`.

## État

- observe v3 (arbre imbriqué, scopes, refs temporaires) : fait.
- act (page : `content/act.js` + `content/act_extra.js` ; popup :
  navigation, onglets, screenshot, lecture de fichier) :
  - `click` : clic DOM sur l'élément désigné par sa ref (erreur si ref
    inconnue, détachée ou élément désactivé) ;
  - `hover` : événements souris synthétiques sur la ref ;
  - `scroll` : page par `dy`, ou élément par ref ramené en vue ;
  - `fill` : remplit (ou ajoute avec `append`) un champ par ref, via le
    setter natif pour que les frameworks voient le changement ;
  - `press` : touche ou raccourci (`Control+Enter`…) sur l'élément
    focalisé, ou sur la ref si elle est donnée ;
  - `select` : choisit une option d'un select natif par valeur, texte ou
    index ;
  - `check` : coche/décoche une case native ou ARIA (défaut : cocher).
- navigation (popup, `chrome.tabs`) : `goto`, `back`, `forward`, `reload`.
  Après une navigation, les refs sont périmées : ré-observer la page.
- attente et lectures (page) : `waitFor` (états visible/hidden/text,
  délai maximal), `getText`, `getAttribute`, `find` (par rôle, tag, nom
  ou texte ; re-collecte la page et renvoie des refs fraîches),
  `extract` (tableau ou liste en données structurées).
- onglets (popup) : `listTabs`, `openTab`, `switchTab`, `closeTab`.
- gestes avancés (page) : `dragAndDrop` (événements HTML5),
  `doubleClick`, `rightClick`, `clickAt`/`moveTo` (coordonnées écran),
  `uploadFile` (l'hôte Rust lit le fichier local, la page le joint au champ).
- `screenshot` (popup, capture PNG de l'onglet visible, affichée dans le popup).
Les 27 actions sont implémentées, plus 8 ajoutées en usage réel par le pont :
`rect`, `focus`, `blur`, `clear`, `listFrames`, `getUrl`, `getTitle`,
`waitForUrl`. `select` gère aussi les listes ARIA personnalisées.
- Pont TCP (service worker + hôte) : fait, 107/107 étapes en vrai Chromium
  (atelier local + Wikipédia, Hacker News, httpbin, DuckDuckGo, example.com).
- Restes connus : clic droit natif et survol CSS demandent une vraie souris
  (événements synthétiques) ; iframes d'une autre origine non parcourues.
- act : clic DOM via ref d'abord, coordonnées à la demande en secours.

## Agent sans IA (`agent`)

Second binaire : exécute des objectifs JSON (`goals/`) par le pont —
observer, choisir la cible, agir avec des moyens de secours, vérifier,
rattraper les imprévus (bannière cookies, modale). Aucun modèle d'IA.
Détails et résultats : [AGENT.md](AGENT.md).

    ./target/release/agent goals/*.json --report rapport.json --shots captures/
