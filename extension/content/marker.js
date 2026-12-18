// marker.js — curseur visible de l'agent dans la page : le même petit curseur
// rose que desktop-observe (dessin de src/marker/art.rs, animation de
// src/marker/scene.rs), porté sur un <canvas>.
// Avant chaque action ciblée (click, fill, select, lecture…), il glisse
// jusqu'à l'élément en semant des étoiles, puis : cœurs et anneau pour un
// clic, bulle « … » pour une frappe, rien de plus pour une lecture. Il dort
// (« zz ») après 8 s sans action et disparaît après 60 s.
// Il ne prend aucun clic (pointer-events:none), n'est pas vu par observe
// (shadow root fermé, balise sans rôle) et ne bouge pas la vraie souris.
// Désactivé par "marker":false dans la requête (ou BROWSER_OBSERVE_MARKER=0
// côté hôte). Fichier réinjectable : uniquement var et fonctions.

var BO_MK = {
  GLIDE: 42, // raideur : toute distance prend environ 0,2 s
  POP: 0.25,
  TAP: 0.6,
  HAPPY: 1, // sourire après un clic
  TYPING: 1.2,
  SLEEP_AFTER: 8,
  GONE_AFTER: 60,
  FADE: 0.5,
  AXIS: 36, // degrés entre la flèche et la verticale
  PUFF: 13,
  PINK: 0xff6fae,
  DARK: 0x4a1f3d,
  WHITE: 0xffffff,
};
var BO_MK_PASTELS = [0xff6fae, 0xffc94d, 0xb58cf5, 0x6cc5ff];
var __boMarker; // instance unique par page (gardée si le script est réinjecté)

// ---------- dessin (art.rs) ----------

function boMkColor(rgb, a) {
  const al = Math.max(0, Math.min(1, a));
  return "rgba(" + ((rgb >> 16) & 255) + "," + ((rgb >> 8) & 255) + "," + (rgb & 255) + "," + al + ")";
}

// m : DOMMatrix en pixels CSS ; le canvas ajoute le devicePixelRatio.
function boMkSet(ctx, m) {
  const d = ctx.__dpr || 1;
  ctx.setTransform(new DOMMatrix().scale(d, d).multiply(m));
}

function boMkStroke(ctx, m, draw, width, style) {
  boMkSet(ctx, m);
  ctx.beginPath();
  draw(ctx);
  ctx.lineWidth = width;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.strokeStyle = style;
  ctx.stroke();
}

function boMkFill(ctx, m, draw, style) {
  boMkSet(ctx, m);
  ctx.beginPath();
  draw(ctx);
  ctx.fillStyle = style;
  ctx.fill("nonzero");
}

function boMkOval(ctx, m, x, y, rx, ry, style) {
  boMkFill(ctx, m, (c) => c.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2), style);
}

function boMkPost(m, dx, dy) {
  return new DOMMatrix().translate(dx, dy).multiply(m);
}

function boMkArrow(c) {
  c.moveTo(0, 6);
  c.lineTo(16, 38);
  c.quadraticCurveTo(0, 33, -16, 38);
  c.closePath();
}

// Flèche dodue : petite tête de flèche gonflée par un épais trait arrondi.
function boMkCursor(ctx, t, face) {
  const a = t.rotate(-BO_MK.AXIS);
  for (let i = 0; i < 4; i++) {
    boMkStroke(ctx, boMkPost(a, 1, 2.5), boMkArrow, BO_MK.PUFF + 5 + i * 2.2, boMkColor(0x3b1030, 0.07));
  }
  boMkStroke(ctx, a, boMkArrow, BO_MK.PUFF + 5, boMkColor(BO_MK.WHITE, 1));
  boMkSet(ctx, a);
  const skin = ctx.createLinearGradient(0, 0, 0, 44);
  skin.addColorStop(0, "#ff86bf");
  skin.addColorStop(0.55, "#ff9fcc");
  skin.addColorStop(1, "#ffc6e0");
  boMkStroke(ctx, a, boMkArrow, BO_MK.PUFF, skin);
  boMkFill(ctx, a, boMkArrow, skin);
  boMkStroke(ctx, a, (c) => { c.moveTo(-6.5, 14); c.lineTo(-13, 27); }, 2.6, boMkColor(BO_MK.WHITE, 0.6));
  // Le visage reste droit, quel que soit l'angle de la flèche.
  const r = (BO_MK.AXIS * Math.PI) / 180;
  boMkFace(ctx, t.translate(28.5 * Math.sin(r), 28.5 * Math.cos(r)), face);
}

function boMkFace(ctx, t, face) {
  const ink = boMkColor(BO_MK.DARK, 1);
  for (const side of [-1, 1]) {
    const x = side * 5.8;
    if (face === "awake") {
      boMkOval(ctx, t, x, 0, 2.2, 3, ink);
      boMkOval(ctx, t, x - 0.6, -1.2, 0.9, 1, boMkColor(BO_MK.WHITE, 1));
    } else {
      const bend = face === "happy" ? -3.4 : 2.6;
      boMkStroke(ctx, t, (c) => { c.moveTo(x - 2.6, 0.8); c.quadraticCurveTo(x, 0.8 + bend, x + 2.6, 0.8); }, 1.5, ink);
    }
    boMkOval(ctx, t, side * 9.8, 4.4, 2.5, 1.6, boMkColor(0xff3d7f, 0.5));
  }
  if (face === "awake") {
    boMkStroke(ctx, t, (c) => {
      c.moveTo(-2.4, 3.2);
      c.quadraticCurveTo(-1.2, 5.4, 0, 3.4);
      c.quadraticCurveTo(1.2, 5.4, 2.4, 3.2);
    }, 1.2, ink);
  } else if (face === "happy") {
    const mouth = (c) => { c.moveTo(-2.5, 3); c.quadraticCurveTo(0, 8.6, 2.5, 3); c.closePath(); };
    boMkFill(ctx, t, mouth, boMkColor(0xc2255c, 1));
    boMkStroke(ctx, t, mouth, 0.9, ink);
  } else {
    boMkOval(ctx, t, 0, 4.4, 1.1, 0.9, ink);
  }
}

// Bord blanc : visible sur n'importe quel fond.
function boMkSticker(ctx, t, draw, rgb, alpha) {
  boMkStroke(ctx, t, draw, 2.4, boMkColor(BO_MK.WHITE, alpha));
  boMkFill(ctx, t, draw, boMkColor(rgb, alpha));
}

function boMkHeart(ctx, t, rgb, alpha) {
  boMkSticker(ctx, t, (c) => {
    c.moveTo(0, 5);
    c.bezierCurveTo(-7.5, -0.5, -4.6, -6, 0, -2.4);
    c.bezierCurveTo(4.6, -6, 7.5, -0.5, 0, 5);
    c.closePath();
  }, rgb, alpha);
}

function boMkStar(ctx, t, rgb, alpha) {
  boMkSticker(ctx, t, (c) => {
    c.moveTo(0, -6);
    c.quadraticCurveTo(0.9, -0.9, 6, 0);
    c.quadraticCurveTo(0.9, 0.9, 0, 6);
    c.quadraticCurveTo(-0.9, 0.9, -6, 0);
    c.quadraticCurveTo(-0.9, -0.9, 0, -6);
    c.closePath();
  }, rgb, alpha);
}

function boMkRing(ctx, t, radius, width, alpha) {
  const circle = (c) => c.arc(0, 0, radius, 0, Math.PI * 2);
  boMkStroke(ctx, t, circle, width + 2, boMkColor(BO_MK.WHITE, alpha * 0.7));
  boMkStroke(ctx, t, circle, width, boMkColor(BO_MK.PINK, alpha));
}

// Bulle avec trois points, chacun levé de lift(i) pixels.
function boMkBubble(ctx, t, lift) {
  const bar = (c) => { c.moveTo(-9, 0); c.lineTo(9, 0); };
  boMkStroke(ctx, t, bar, 20, boMkColor(0xffa9d0, 1));
  boMkStroke(ctx, t, bar, 17, boMkColor(BO_MK.WHITE, 1));
  for (let i = 0; i < 3; i++) boMkOval(ctx, t, i * 6.5 - 6.5, 1 - lift(i), 2, 2, boMkColor(BO_MK.PINK, 1));
}

function boMkZzz(ctx, t) {
  for (const [x, y, s] of [[0, 0, 1], [9, -8, 0.7]]) {
    const z = (c) => { c.moveTo(x, y); c.lineTo(x + 6 * s, y); c.lineTo(x, y + 6 * s); c.lineTo(x + 6 * s, y + 6 * s); };
    boMkStroke(ctx, t, z, 4, boMkColor(BO_MK.WHITE, 1));
    boMkStroke(ctx, t, z, 1.7, boMkColor(0x9a6fe0, 1));
  }
}

// ---------- animation (scene.rs) ----------

function boMkSmooth(p) {
  p = Math.max(0, Math.min(1, p));
  return p * p * (3 - 2 * p);
}

// 0 à 1 avec un petit rebond au-dessus de 1.
function boMkPop(p) {
  const q = Math.max(0, Math.min(1, p)) - 1;
  return 1 + 2.7 * q * q * q + 1.7 * q * q;
}

// Ressort à amortissement critique, exact pour tout pas de temps.
function boMkGlide(pos, speed, target, dt) {
  const gap = pos - target;
  const push = speed + BO_MK.GLIDE * gap;
  const decay = Math.exp(-BO_MK.GLIDE * dt);
  return [target + (gap + push * dt) * decay, (speed - BO_MK.GLIDE * push * dt) * decay];
}

function boMkScene() {
  const NEVER = -Infinity;
  return {
    now: 0, pos: [0, 0], speed: [0, 0], target: [0, 0], next: "glide",
    acted: NEVER, shown: NEVER, tapped: NEVER, typing: [NEVER, NEVER],
    walked: 0, count: 0, bits: [], arrived: true,
  };
}

function boMkSince(s, t) {
  return s.now - t;
}

function boMkVisible(s) {
  return boMkSince(s, s.acted) < BO_MK.GONE_AFTER + BO_MK.FADE;
}

function boMkAct(s, x, y, effect, now) {
  s.now = now;
  s.target = [x, y];
  if (!boMkVisible(s)) {
    s.pos = [x, y];
    s.speed = [0, 0];
    s.shown = now;
  }
  s.acted = now;
  s.next = effect;
  s.arrived = false;
}

function boMkAdvance(s, now) {
  const dt = Math.max(0, now - s.now);
  s.now = now;
  const before = s.pos.slice();
  const gx = boMkGlide(s.pos[0], s.speed[0], s.target[0], dt);
  const gy = boMkGlide(s.pos[1], s.speed[1], s.target[1], dt);
  s.pos = [gx[0], gy[0]];
  s.speed = [gx[1], gy[1]];
  const left = Math.hypot(s.target[0] - s.pos[0], s.target[1] - s.pos[1]);
  if (left < 0.5 && Math.hypot(s.speed[0], s.speed[1]) < 20) {
    s.pos = s.target.slice();
    s.speed = [0, 0];
  }
  s.bits = s.bits.filter((b) => now - b.born < b.life);
  boMkLeaveStars(s, before);
  if (left < 10) boMkArrive(s);
}

// Une étoile tous les quelques pixels, hors du corps du curseur.
function boMkLeaveStars(s, before) {
  const EVERY = 15;
  const step = [s.pos[0] - before[0], s.pos[1] - before[1]];
  const len = Math.hypot(step[0], step[1]);
  let at = EVERY - s.walked;
  s.walked += len;
  while (s.walked >= EVERY) {
    s.walked -= EVERY;
    const k = at / len;
    const turn = s.count * 2.4;
    at += EVERY;
    s.bits.push({
      heart: false,
      from: [before[0] + step[0] * k + 17 + 9 * Math.cos(turn), before[1] + step[1] * k + 23 + 9 * Math.sin(turn)],
      fly: [6 * Math.cos(turn), 10 + 4 * Math.sin(turn)],
      born: s.now, life: 0.7, size: 0.65 + 0.2 * (s.count % 3),
      rgb: BO_MK_PASTELS[s.count % BO_MK_PASTELS.length],
    });
    s.count++;
  }
}

function boMkArrive(s) {
  s.arrived = true;
  const effect = s.next;
  s.next = "glide";
  if (effect === "tap") {
    s.tapped = s.now;
    // Un éventail de cœurs autour de la pointe, loin du corps.
    for (let i = 0; i < 7; i++) {
      const ang = 2.1 + i * 0.68;
      const reach = 34 + 8 * (i % 2);
      s.bits.push({
        heart: true,
        from: [s.target[0] + 8 * Math.cos(ang), s.target[1] + 8 * Math.sin(ang)],
        fly: [reach * Math.cos(ang), reach * Math.sin(ang) - 6],
        born: s.now, life: 0.8, size: 0.8 + 0.25 * (i % 3),
        rgb: BO_MK_PASTELS[i % BO_MK_PASTELS.length],
      });
    }
  } else if (effect === "type") {
    const start = s.now < s.typing[1] ? s.typing[0] : s.now;
    s.typing = [start, s.now + BO_MK.TYPING];
  }
}

// Secondes avant le prochain changement d'image : 0 tant que ça bouge,
// null une fois le curseur parti.
function boMkStillFor(s) {
  const idle = boMkSince(s, s.acted);
  const inRange = (v, a) => v >= a && v < a + BO_MK.FADE;
  const moving = s.pos[0] !== s.target[0] || s.pos[1] !== s.target[1] || s.bits.length > 0 ||
    boMkSince(s, s.shown) < BO_MK.POP || boMkSince(s, s.tapped) < BO_MK.HAPPY ||
    s.now < s.typing[1] || inRange(idle, BO_MK.SLEEP_AFTER) || inRange(idle, BO_MK.GONE_AFTER);
  if (moving) return 0;
  for (const t of [BO_MK.SLEEP_AFTER, BO_MK.GONE_AFTER]) if (t > idle) return t - idle;
  return null;
}

function boMkDraw(s, ctx) {
  const [x, y] = s.pos;
  const idle = boMkSince(s, s.acted);
  const tap = boMkSince(s, s.tapped);
  const asleep = idle >= BO_MK.SLEEP_AFTER;
  const at = (px, py) => new DOMMatrix().translate(px, py);

  if (tap < BO_MK.TAP) {
    const p = tap / BO_MK.TAP;
    const out = 1 - (1 - p) * (1 - p);
    boMkRing(ctx, at(x, y), 5 + 25 * out, 3.5 * (1 - p) + 0.5, 1 - boMkSmooth(p));
  }
  boMkDrawBits(s, ctx, false);

  // Écrasé comme une gelée par un clic, penché dans la glissade.
  const squash = tap < BO_MK.TAP ? 0.22 * Math.exp(-6 * tap) * Math.sin(20 * tap) : 0;
  const lean = 18 * Math.tanh(s.speed[0] / 4000);
  const size = boMkPop(boMkSince(s, s.shown) / BO_MK.POP);
  const body = at(x, y).rotate(lean).scale(size * (1 + squash), size * (1 - squash));
  const face = asleep ? "asleep" : tap < BO_MK.HAPPY ? "happy" : "awake";
  boMkCursor(ctx, body, face);
  boMkDrawBits(s, ctx, true);

  if (s.now < s.typing[1]) {
    const t = boMkSince(s, s.typing[0]);
    const sz = boMkPop(t / BO_MK.POP) * boMkSmooth(-boMkSince(s, s.typing[1]) / 0.15);
    if (sz > 0) {
      boMkBubble(ctx, at(x + 46, y + 2).scale(sz, sz), (i) => 3.2 * Math.max(0, Math.sin(Math.PI * 2 * 1.5 * t - i * 0.9)));
    }
  }
  if (asleep) boMkZzz(ctx, at(x + 40, y + 2));

  return (1 - 0.4 * boMkSmooth((idle - BO_MK.SLEEP_AFTER) / BO_MK.FADE)) *
    (1 - boMkSmooth((idle - BO_MK.GONE_AFTER) / BO_MK.FADE));
}

function boMkDrawBits(s, ctx, heart) {
  for (const b of s.bits) {
    if (b.heart !== heart) continue;
    const p = boMkSince(s, b.born) / b.life;
    const out = 1 - Math.pow(1 - p, 3);
    const alpha = 1 - boMkSmooth(p * 2 - 1);
    const size = b.size * boMkSmooth(p * 6) * (1 - 0.5 * boMkSmooth(p * 2 - 1));
    if (alpha <= 0 || size <= 0) continue;
    const t = new DOMMatrix().translate(b.from[0] + b.fly[0] * out, b.from[1] + b.fly[1] * out).scale(size, size);
    if (heart) boMkHeart(ctx, t, b.rgb, alpha);
    else boMkStar(ctx, t, b.rgb, alpha);
  }
}

// ---------- calque dans la page ----------

function boMkNow() {
  return performance.now() / 1000;
}

function boMkLayer() {
  if (__boMarker && __boMarker.host.isConnected) return __boMarker;
  if (!__boMarker) {
    const host = document.createElement("bo-marker");
    host.setAttribute("aria-hidden", "true");
    host.style.cssText =
      "all:initial;position:fixed;left:0;top:0;width:0;height:0;pointer-events:none;z-index:2147483647;";
    const root = host.attachShadow({ mode: "closed" });
    const canvas = document.createElement("canvas");
    canvas.style.cssText = "position:fixed;left:0;top:0;pointer-events:none;display:none;";
    root.appendChild(canvas);
    __boMarker = { host, canvas, ctx: canvas.getContext("2d"), scene: boMkScene(), timer: null, waiters: [] };
    window.addEventListener("resize", () => { if (__boMarker.timer === null) boMkTick(); });
  }
  (document.documentElement || document.body).appendChild(__boMarker.host);
  return __boMarker;
}

function boMkResize(mk) {
  const dpr = window.devicePixelRatio || 1;
  const w = window.innerWidth;
  const h = window.innerHeight;
  if (mk.canvas.width !== Math.round(w * dpr) || mk.canvas.height !== Math.round(h * dpr)) {
    mk.canvas.width = Math.round(w * dpr);
    mk.canvas.height = Math.round(h * dpr);
    mk.canvas.style.width = w + "px";
    mk.canvas.style.height = h + "px";
  }
  mk.ctx.__dpr = dpr;
}

// Dessine tant que quelque chose bouge, sinon dort jusqu'au prochain état.
function boMkTick() {
  const mk = __boMarker;
  if (!mk) return;
  mk.timer = null;
  const s = mk.scene;
  boMkAdvance(s, boMkNow());
  if (s.arrived && mk.waiters.length) mk.waiters.splice(0).forEach((w) => w());
  const ctx = mk.ctx;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, mk.canvas.width, mk.canvas.height);
  if (!boMkVisible(s)) {
    mk.canvas.style.display = "none";
    return;
  }
  boMkResize(mk);
  mk.canvas.style.display = "block";
  mk.canvas.style.opacity = String(boMkDraw(s, ctx));
  const still = boMkStillFor(s);
  if (still === null) {
    mk.canvas.style.display = "none";
  } else if (still === 0) {
    // Onglet caché : pas de requestAnimationFrame, on garde un minuteur.
    mk.timer = document.hidden
      ? { raf: false, id: setTimeout(boMkTick, 16) }
      : { raf: true, id: requestAnimationFrame(boMkTick) };
  } else {
    mk.timer = { raf: false, id: setTimeout(boMkTick, Math.max(16, still * 1000)) };
  }
}

// Envoie le curseur en (x, y) du viewport ; résolu à l'arrivée (0,7 s max).
function boMarkerShow(x, y, effect) {
  const mk = boMkLayer();
  boMkAct(mk.scene, x, y, effect, boMkNow());
  if (mk.timer !== null) {
    if (mk.timer.raf) cancelAnimationFrame(mk.timer.id);
    else clearTimeout(mk.timer.id);
    mk.timer = null;
  }
  return new Promise((resolve) => {
    mk.waiters.push(resolve);
    setTimeout(resolve, 700);
    boMkTick();
  });
}

// ---------- quelle action, quel point ----------

var BO_MK_EFFECT = {
  click: "tap", doubleClick: "tap", rightClick: "tap", clickAt: "tap", check: "tap",
  select: "tap", uploadFile: "tap",
  fill: "type", press: "type", clear: "type",
  hover: "glide", moveTo: "glide", focus: "glide", blur: "glide", rect: "glide",
  getText: "glide", getAttribute: "glide", extract: "glide", scroll: "glide",
  dragAndDrop: "glide",
};
// Lectures : on ne fait pas défiler la page pour montrer le curseur.
var BO_MK_READS = new Set(["getText", "getAttribute", "extract", "rect", "blur"]);

function boMkCenter(el) {
  if (!el || !el.isConnected || el.getClientRects().length === 0) return null;
  const v = boViewportRect(el);
  const x = v.left + v.width / 2;
  const y = v.top + v.height / 2;
  if (x < 0 || y < 0 || x > window.innerWidth || y > window.innerHeight) return null;
  return [x, y];
}

function boMkElement(msg, action) {
  if (msg.ref) {
    const el = __boRefs.get(msg.ref);
    if (el && el.isConnected && el.getClientRects().length > 0 && !BO_MK_READS.has(action) && action !== "scroll") {
      boReveal(el);
    }
    return el || null;
  }
  if (msg.selector) {
    try {
      return document.querySelector(msg.selector);
    } catch (e) {
      return null;
    }
  }
  if (action === "press") {
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    try {
      while (el && el.tagName === "IFRAME" && el.contentDocument && el.contentDocument.activeElement) {
        el = el.contentDocument.activeElement;
      }
    } catch (e) {
      /* frame inaccessible */
    }
    return el && el !== document.body && el !== document.documentElement ? el : null;
  }
  return null;
}

// Avant l'action : promesse résolue quand le curseur est arrivé, ou null
// s'il n'y a rien à montrer (action sans cible, curseur désactivé).
function boMarkerBefore(msg) {
  try {
    if (!msg || msg.marker === false || window !== window.top) return null;
    const action = msg.action;
    const effect = BO_MK_EFFECT[action];
    if (!effect) return null;
    if (action === "clickAt" || action === "moveTo") {
      return boMarkerShow(Number(msg.x || 0), Number(msg.y || 0), effect);
    }
    if (action === "dragAndDrop") {
      const from = boMkCenter(boMkElement(msg, action));
      const dest = msg.targetRef ? __boRefs.get(msg.targetRef) : null;
      if (!from) return null;
      return boMarkerShow(from[0], from[1], "glide").then(() => {
        const to = boMkCenter(dest);
        return to ? boMarkerShow(to[0], to[1], "tap") : null;
      });
    }
    const p = boMkCenter(boMkElement(msg, action));
    return p ? boMarkerShow(p[0], p[1], effect) : null;
  } catch (e) {
    return null; // le curseur ne doit jamais empêcher une action
  }
}
