# browser-observe — résumé : du observe au act (décembre 2026)

Le pendant navigateur de desktop-observe : même logique (un petit serveur
local expose une surface en texte, jamais de captures pour percevoir),
deuxième outil, Chromium seul. Le JS voit la page, le Rust décide.

## L'idée et les décisions

- Extension Chromium Manifest V3 + hôte natif Rust en Native Messaging
  (aucun port ouvert), comme desktop-observe avait son serveur TCP.
- Pas 100 % Rust : une page ne peut exécuter que du JS. Le JS est un
  relais aveugle (lit le DOM, clique) ; toute la logique (filtrage,
  rôles, assemblage, lecture de fichiers) est dans l'hôte Rust.
- On clique dans le DOM d'abord (robuste aux animations et au hors-écran) ;
  les coordonnées ne sont calculées qu'à la demande, pour le clic de secours.
- Chaque élément reçoit une ref temporaire (`e1, e2…`) pendant le snapshot ;
  content.js garde la vraie référence DOM dans une Map en mémoire.
  Les refs sont périmées à chaque re-collecte et après une navigation.
- Chrome exclu de desktop-observe parce que l'agent avait déjà une
  extension DOM interne : cet outil la refait proprement, en séparé.

## observe : les trois versions

- v1 : liste plate d'éléments interactifs avec coordonnées — remplacée.
- v2 : `id, role, name, disabled`, états ARIA (checked, selected, expanded,
  pressed, current), titres et paragraphes pour la lecture, coordonnées
  retirées du flux.
- v3 (actuelle) : arbre imbriqué façon site réel (`children`), `snapshot_id`,
  bloc `viewport` (scrollY, scrollHeight, progress, canScrollUp/Down),
  `refCount`, `truncated`, `partiallyVisible`. Scope `viewport` par défaut
  (écran visible seulement), `full_page` à la demande depuis le popup.
  Rôles implicites dérivés côté Rust (link, button, textbox, heading…).
- Bug réel vu sur Excellence Team : les textes enfants dupliquaient les
  parents (mots animés du titre, compteurs 1 à 12). Corrigé côté Rust :
  un nœud qui « parle » (titre, paragraphe, interactif, texte) masque les
  textes descendants ; les interactifs nichés survivent.

Modules : JS en `content/names.js` (lectures), `content/collect.js`
(snapshot, refs, parents, viewport), `content.js` (colle) ; Rust en
`main.rs` (boucle), `framing.rs`, `protocol.rs`, `roles.rs`, `observe.rs`,
`files.rs` (lecture de fichiers pour uploadFile).

## act : les 27 actions

Page (content/act.js) : click DOM par ref, hover, scroll (page ou élément
en vue), fill (setter natif, les frameworks voient le changement), press
(touche/raccourci), select (select natif par valeur/texte/index),
check (case native ou ARIA).
Page (content/act_extra.js) : waitFor (visible/hidden/text, délai maximal),
dragAndDrop (événements HTML5), doubleClick, rightClick, uploadFile
(l'hôte Rust lit le fichier local jusqu'à 10 Mo, la page le joint),
getText, getAttribute, find (role/tag/nom/texte, refs fraîches),
extract (tableau ou liste en lignes), clickAt/moveTo (coordonnées écran).
Popup (chrome.tabs) : goto, back, forward, reload, listTabs, openTab,
switchTab, closeTab, screenshot (PNG affiché dans le popup).

## Pont TCP et usage réel (branche feat/outil-navigateur)

- Service worker MV3 (`background.js` + `background/tabs.js`, `page.js`) :
  port `connectNative` permanent, keepalive de l'hôte toutes les 20 s,
  alarme de reconnexion, reprise en 1 s si l'hôte meurt.
- L'hôte lancé par le worker ouvre `127.0.0.1:8766` (8765 reste à
  desktop-observe) : une ligne JSON par requête, comme desktop-observe.
  Le popup garde son chemin `sendNativeMessage` (hôte à part, sans port).
- Logique côté Rust : `actions.rs` (catalogue, noms tolérants, validation,
  délais), `router.rs`, `find.rs` (rôles implicites, sans accents),
  `bridge.rs` (commandes numérotées, fichiers en morceaux de 512 Ko),
  `server.rs`, `config.rs`, `base64.rs`. 26 tests unitaires.
- Corrigé en pilotant de vrais sites :
  - waitFor, clickAt, extract, find sans ref échouaient tous (act.js
    interceptait toute action sans ref) ;
  - « Receiving end does not exist » après goto/reload : le worker attend le
    chargement et réinjecte les content scripts ;
  - observe juste après un clic qui navigue renvoyait l'ancienne page : le
    worker attend la nouvelle (`navigated`, `url`) ;
  - `chrome.tabs.goBack` répondait « pas de page » après pushState : back et
    forward passent par `history.go` ;
  - refs invalidées par chaque find : refs stables par élément ;
  - champs sans nom (label ignoré), case nommée « on », select nommé avec
    toutes ses options : nom accessible refait (aria-labelledby, label) ;
  - `find role=searchbox` renvoyait des textes : synonymes de rôles resserrés ;
  - clic DOM qui passait sous une bannière cookies : refus avec `obscuredBy` ;
  - Entrée ne soumettait rien (événement synthétique) : effets par défaut.
- Ajouts : listes ARIA personnalisées dans `select`, Shadow DOM ouvert,
  iframes de même origine (autre origine signalée), `value` des champs dans
  observe, rôles `file` et `group`, actions `rect`, `focus`, `blur`,
  `clear`, `listFrames`, `getUrl`, `getTitle`, `waitForUrl`, `scroll to`,
  `waitFor text/name`, capture écrite sur disque par l'hôte.
- Résultat : 107/107 étapes en un passage (atelier local 79, Wikipédia 9,
  Hacker News 5, httpbin 7, DuckDuckGo 4, example.com 3). Détail dans PROTOCOLE.md.

## Observe différentiel (branche feat/observe-differentiel)

- Idée d'Octave : renvoyer seulement ce qui a changé depuis le dernier
  observe. `{"type":"observe","since_snapshot_id":"s…"}` → `added` (sous-arbres avec
  `parent` et `index`), `modified` (champs changés seulement), `removed`
  (identifiants), `unchanged`. Sans le champ : le complet habituel.
- Diff calculé en Rust entre deux snapshots complets (`src/diff.rs`, cache LRU
  de 32) : le JS reste un relais. Repli automatique vers le complet
  (`fallback_reason`) : `unknown_snapshot`, `tab_changed`, `document_changed`,
  `scope_changed`, `diff_too_large` (le diff ne coûte jamais plus que le complet).
- Identifiants stables : `ref` (e…) inchangé ; `tid` (t…) pour les nœuds
  textuels ; `doc_id` tiré au chargement du content script ; `tab_id` posé par
  le service worker. Le couple (onglet, document) évite les collisions après
  navigation ou rechargement.
- Mesures réelles (Chrome, tiktoken o200k_base) : modale 1 854 → 201 tk ;
  étape de formulaire ~1 780 → ~110 tk ; page inchangée 1 813 → ~96 tk,
  Wikipédia full_page 18 807 → 101 tk, Hacker News 7 898 → 94 tk ;
  défilement Wikipédia viewport 4 105 → 1 383 tk. Diff Rust : médiane
  58 µs, max 916 µs. Aller-retour identique au complet (la page collecte
  toujours tout) : le gain est en tokens, pas en latence. Coût des `tid`
  sur le complet : +4 à +13 %. Détail dans PROTOCOLE.md.
- 13 tests unitaires de plus (39 hôte + 14 agent), 107/107 étapes du pont et
  7/7 objectifs de l'agent toujours réussis.

## Tests

Réussis, en vrai Chrome par l'utilisateur : observe Excellence Team,
fix des doublons confirmé au deuxième observe, clic e12 (« Voir nos
projets ») qui navigue, goto après défilement de la liste d'actions.
Prouvés seuls en Chrome headless (vrais modules dans une page de test) :
fill (« bonjour test ») + press Control+Enter avec Ctrl vu par la page ;
select par valeur et par texte avec événements change ; check natif
idempotent et case ARIA ; double-clic et clic droit comptés une fois ;
glisser-déposer avec donnée transportée (« hello-dnd ») ; fichier joint
et relu (« contenu du fichier ») ; getText et attribut `data-x=42` ;
tableau extrait en lignes ; clic et mouvement aux coordonnées reçus ;
waitFor résolu à 300 ms ; find sans doublon. L'hôte Rust read_file est
vérifié au caractère près (base64, erreurs, fichier absent).

## Limites connues

- hover CSS et menu clic droit natif : événements synthétiques seulement,
  il faut une vraie souris pour le rendu visuel.
- dragAndDrop : événements HTML5, pas de glisser-déposer de fichiers OS.
- onglets et screenshot : contexte chrome.tabs (popup ou service worker),
  pas depuis la page elle-même.
- iframes d'une autre origine non parcourues ; Shadow DOM fermé invisible ;
  dialogues JS natifs (alert, confirm) non gérés.
- Boucle agent : faite (branche feat/boucle-decision, voir AGENT.md),
  7/7 objectifs réussis en un passage (75 étapes, 21 s).
- Observe différentiel : fait (branche feat/observe-differentiel), l'agent
  ne s'en sert pas encore.
- Reste à faire : le pont MCP, Windows plus tard.

## Commandes utiles

- Lancer les objectifs : `./target/release/agent goals/*.json --shots captures/ --report rapport.json`

- Compiler l'hôte : `cargo build --release --manifest-path /home/precieux/browser-observe/Cargo.toml`
- Installer l'hôte : `./install.sh <ID-extension> [adresse]` (ID sur chrome://extensions)
- Tester le pont : première ligne `{"type":"auth","token":"…"}` avec le jeton
  de `~/.local/share/browser-observe/token`, puis `{"type":"ping"}` (voir README).
- Sécurité du pont : jeton aléatoire par démarrage (fichier 0600) ; HTTP,
  mauvais jeton ou JSON invalide → connexion fermée. Sans ça, un site web
  pouvait piloter le pont par un simple fetch() vers 127.0.0.1:8766.
- Harnais Python de l'hôte : `/tmp/browser_observe_harness.py`, `/tmp/host_file_test.py`
- Pages de test headless : `/tmp/bo_test.html`, `/tmp/bo_test2.html`, `/tmp/bo_test3.html`
