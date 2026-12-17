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

- select : selects natifs seulement (listbox personnalisées plus tard).
- hover CSS et menu clic droit natif : événements synthétiques seulement,
  il faut une vraie souris pour le rendu visuel.
- dragAndDrop : événements HTML5, pas de glisser-déposer de fichiers OS.
- onglets et screenshot vivent dans le popup (contexte chrome.tabs),
  pas accessibles depuis la page elle-même.
- Reste à faire : le pont MCP et la boucle agent (comme desktop-observe),
  pousser browser-observe sur GitHub, Windows plus tard.

## Commandes utiles

- Compiler l'hôte : `cargo build --release --manifest-path /home/precieux/browser-observe/Cargo.toml`
- Installer l'hôte : `./install.sh <ID-extension>` (ID sur chrome://extensions)
- Harnais Python de l'hôte : `/tmp/browser_observe_harness.py`, `/tmp/host_file_test.py`
- Pages de test headless : `/tmp/bo_test.html`, `/tmp/bo_test2.html`, `/tmp/bo_test3.html`
