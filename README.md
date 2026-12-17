# browser-observe

Playwright-like pour le navigateur, sans captures d'écran : l'extension
expose le DOM en arbre texte (observe), un hôte natif Rust fait la logique,
et le JS ne fait que relayer. Même architecture que desktop-observe.

## Architecture (modulaire)

```
page web ──content.js ──▶ popup ──Native Messaging──▶ hôte Rust (main)
            │  content/names.js   (lectures DOM)          │
            │  content/collect.js (snapshot, refs)         ├─ framing.rs (trames)
            └─ snapshot plat + parents                     ├─ protocol.rs (JSON)
                                                           ├─ roles.rs (rôles)
                                                           └─ observe.rs (arbre)
```

- `extension/content/names.js` : nom accessible, texte, texte direct,
  états ARIA d'un élément. Aucune collecte.
- `extension/content/collect.js` : collecte les candidats visibles
  (interactifs, titres, paragraphes, conteneurs, textes), calcule les
  parents, les drapeaux viewport et les refs temporaires `e1, e2…`
  (Map ref → élément gardée en mémoire pour les futures actions).
  Aucune coordonnée n'est envoyée.
- `extension/content.js` : colle, répond aux messages du popup.
- `src/main.rs` : boucle de trames. `framing.rs` : Native Messaging.
  `protocol.rs` : formes JSON. `roles.rs` : classification et rôles
  implicites. `observe.rs` : assemblage de l'arbre, élagage, scopes,
  plafond 500, comptages.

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

## Installation

1. `chrome://extensions` → activer le « Mode développeur » →
   « Charger l'extension non empaquetée » → choisir le dossier `extension/`.
2. Copier l'ID affiché sur la carte de l'extension.
3. `./install.sh <ID-extension>` (compile en release, écrit les manifestes
   d'hôte natif pour Chrome et Chromium).
4. Recharger l'extension, ouvrir une page web, cliquer l'icône :
   le popup affiche le JSON observe. Choisir « Écran visible » ou
   « Page complète » dans le menu du popup.

## Protocole (Native Messaging : longueur LE 4 octets + JSON)

Requête : `{"type":"observe","page":{…snapshot de content.js…}}`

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
Les 27 actions sont implémentées. Restes connus : `select` ne vise que
les selects natifs (listbox personnalisées plus tard) ; clic droit natif
et survol CSS demandent une vraie souris (événements synthétiques).
- act : clic DOM via ref d'abord, coordonnées à la demande en secours.
