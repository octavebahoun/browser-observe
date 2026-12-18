// Application de démonstration : comportements typiques des vraies apps.
const $ = (s) => document.querySelector(s);

// Bannière cookies : affichée une fois par session, après un court délai.
if (!sessionStorage.getItem("cookies")) {
  setTimeout(() => ($("#cookie-banner").style.display = "flex"), 600);
}
for (const id of ["#cookie-accept", "#cookie-refuse"]) {
  $(id).addEventListener("click", () => {
    sessionStorage.setItem("cookies", id);
    $("#cookie-banner").style.display = "none";
  });
}

// Champ « contrôlé » façon React : l'état vient des événements input.
let state = { nom: "" };
const nom = $("#nom");
nom.addEventListener("input", (e) => { state.nom = e.target.value; });
nom.addEventListener("blur", () => { nom.value = state.nom; }); // re-rendu

// Combobox personnalisée : options rendues à l'ouverture, choix au mousedown.
const PAYS = ["Belgique", "Canada", "France", "Sénégal", "Suisse"];
const pays = $("#pays"), list = $("#pays-list");
let paysChoisi = "";
pays.addEventListener("click", () => {
  const open = pays.getAttribute("aria-expanded") === "true";
  if (open) { list.hidden = true; pays.setAttribute("aria-expanded", "false"); return; }
  setTimeout(() => {
    list.innerHTML = "";
    for (const p of PAYS) {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.dataset.value = p.toLowerCase();
      li.textContent = p;
      li.addEventListener("mousedown", (e) => {
        e.preventDefault();
        paysChoisi = p;
        pays.textContent = p;
        list.hidden = true;
        pays.setAttribute("aria-expanded", "false");
      });
      list.appendChild(li);
    }
    list.hidden = false;
    pays.setAttribute("aria-expanded", "true");
  }, 200);
});

const news = $("#news");
news.addEventListener("click", () => {
  const v = news.getAttribute("aria-checked") !== "true";
  news.setAttribute("aria-checked", String(v));
  news.textContent = (v ? "☑" : "☐") + " Recevoir la newsletter";
});

let fichier = null;
$("#fichier").addEventListener("change", async (e) => {
  const f = e.target.files[0];
  if (!f) return;
  const txt = await f.text();
  fichier = f.name;
  $("#fichier-info").textContent = f.name + " (" + f.size + " o) : « " + txt.split("\n")[0].slice(0, 40) + " »";
});

$("#form").addEventListener("submit", (e) => {
  e.preventDefault();
  const email = $("#email").value;
  if (!/^[^@\s]+@[^@\s]+\.[a-z]{2,}$/i.test(email)) {
    $("#email-err").textContent = "Adresse email invalide";
    $("#resultat").textContent = "";
    return;
  }
  $("#email-err").textContent = "";
  if (!$("#cgu").checked) { $("#resultat").textContent = "Merci d'accepter les conditions."; return; }
  const freq = document.querySelector("input[name=freq]:checked");
  const plan = $("#plan").selectedOptions[0].textContent;
  $("#resultat").textContent = "Merci " + state.nom + ", inscription enregistrée (" + (paysChoisi || "pays ?") +
    ", " + plan + ", " + (freq ? freq.value : "—") + ", newsletter " + (news.getAttribute("aria-checked") === "true" ? "oui" : "non") +
    (fichier ? ", pièce : " + fichier : "") + ").";
});

// Modale.
$("#open-modal").addEventListener("click", () => ($("#modal").style.display = "flex"));
$("#close-modal").addEventListener("click", () => ($("#modal").style.display = "none"));

// Menu ARIA.
$("#menu-btn").addEventListener("click", () => {
  const m = $("#menu");
  m.hidden = !m.hidden;
  $("#menu-btn").setAttribute("aria-expanded", String(!m.hidden));
});
for (const li of document.querySelectorAll("#menu li")) {
  li.addEventListener("click", () => {
    $("#menu-out").textContent = "Action : " + li.textContent;
    $("#menu").hidden = true;
    $("#menu-btn").setAttribute("aria-expanded", "false");
  });
}

// Contenu dynamique.
$("#load").addEventListener("click", () => {
  $("#results").innerHTML = "<li>Chargement…</li>";
  setTimeout(() => {
    $("#results").innerHTML = ["Devis 2026-118 — accepté", "Facture 2026-077 — payée", "Relance 2026-031 — envoyée"]
      .map((t) => "<li>" + t + "</li>").join("");
  }, 1200);
});

$("#hover-me").addEventListener("mouseenter", () => ($("#tooltip").style.display = "inline"));
$("#hover-me").addEventListener("mouseleave", () => ($("#tooltip").style.display = "none"));
$("#dbl").addEventListener("dblclick", () => ($("#dbl-out").textContent = "Mode édition activé"));
$("#ctx-zone").addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const m = $("#ctx");
  m.style.display = "block";
  m.style.left = e.pageX + "px";
  m.style.top = e.pageY + "px";
});
for (const li of document.querySelectorAll("#ctx li")) {
  li.addEventListener("click", () => { $("#ctx-out").textContent = "Menu : " + li.textContent; $("#ctx").style.display = "none"; });
}
$("#map").addEventListener("click", (e) => {
  const r = e.currentTarget.getBoundingClientRect();
  $("#map-out").textContent = "Point posé à " + Math.round(e.clientX - r.left) + "," + Math.round(e.clientY - r.top);
});

// Glisser-déposer HTML5.
for (const c of document.querySelectorAll(".card")) {
  c.addEventListener("dragstart", (e) => e.dataTransfer.setData("text/plain", c.id));
}
const done = $("#done");
done.addEventListener("dragover", (e) => e.preventDefault());
done.addEventListener("drop", (e) => {
  e.preventDefault();
  const id = e.dataTransfer.getData("text/plain");
  if (id) done.appendChild(document.getElementById(id));
});

let bottom = 0;
$("#bottom").addEventListener("click", () => ($("#bottom-out").textContent = ++bottom + " clic" + (bottom > 1 ? "s" : "")));

// Navigation SPA : hash et pushState.
function route() {
  const h = location.hash.replace("#/", "") || (location.pathname.startsWith("/vue/") ? location.pathname.slice(5) : "accueil");
  $("#route").textContent = "Vue : " + h;
  document.title = "Atelier — " + h;
}
window.addEventListener("hashchange", route);
window.addEventListener("popstate", route);
$("#push").addEventListener("click", (e) => { e.preventDefault(); history.pushState({}, "", "/vue/commandes"); route(); });
route();

// Composant à Shadow DOM ouvert.
customElements.define("atelier-chat", class extends HTMLElement {
  connectedCallback() {
    const root = this.attachShadow({ mode: "open" });
    root.innerHTML = '<div style="padding:6px;border:1px solid #aac"><p>Assistance en ligne</p>' +
      '<input id="msg" aria-label="Votre message"> <button id="send">Envoyer le message</button><p id="log"></p></div>';
    root.querySelector("#send").addEventListener("click", () => {
      root.querySelector("#log").textContent = "Message envoyé : " + root.querySelector("#msg").value;
    });
  }
});
