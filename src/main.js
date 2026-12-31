// La marca de tiempo se toma antes que cualquier otra cosa: mide la espera real.
const t0 = performance.now();

// Nombres con prefijo propio: Tauri inyecta scripts en el mismo ambito global.
const I18N = window.__I18N__;
const lang = I18N ? I18N.lang : "es";
if (I18N) I18N.applyStatic();
const hasTauri = typeof window.__TAURI__ !== "undefined";
const tauriInvoke = hasTauri && window.__TAURI__.core ? window.__TAURI__.core.invoke.bind(window.__TAURI__.core) : null;
const tauriWindowApi = hasTauri && window.__TAURI__.window ? window.__TAURI__.window : null;
const appWindow = tauriWindowApi && tauriWindowApi.getCurrentWindow ? tauriWindowApi.getCurrentWindow() : null;
const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const finePointer = window.matchMedia("(hover: hover) and (pointer: fine)");

const appEl = document.getElementById("app");
const listEl = document.getElementById("list");
const emptyEl = document.getElementById("empty");
const searchEl = document.getElementById("search");
const refreshEl = document.getElementById("refresh");
const filtersEl = document.getElementById("filters");
const rowHeadEl = document.getElementById("row-head");
const detailEl = document.getElementById("detail");
const modalRootEl = document.getElementById("modal-root");
const appVersionEl = document.getElementById("tb-version");
const tbUpdateEl = document.getElementById("tb-update");
const chipCache = document.getElementById("chip-cache");
const chipScan = document.getElementById("chip-scan");
const chipVisible = document.getElementById("chip-visible");
const chipCount = document.getElementById("chip-count");
const chipSize = document.getElementById("chip-size");
const chipSizes = document.getElementById("chip-sizes");
const btnDisk = document.getElementById("btn-disk");
const btnHistory = document.getElementById("btn-history");
const btnQueue = document.getElementById("btn-queue");
const btnSettings = document.getElementById("btn-settings");
const queueBadge = document.getElementById("queue-badge");
const queueSelectedBtn = document.getElementById("queue-selected");
const checkAll = document.getElementById("check-all");
const ctxMenuEl = document.getElementById("ctx-menu");
const fPublisher = document.getElementById("f-publisher");
const fDate = document.getElementById("f-date");
const fSize = document.getElementById("f-size");
const filterClear = document.getElementById("filter-clear");

// Filas virtualizadas: altura fija + relleno superior de 4 px.
const ROW_H = 44;
const LIST_PAD = 4;
const OVERSCAN = 6;

const state = {
  apps: [],
  filtered: [],
  filter: "all",
  sortKey: "name",
  sortDir: "asc",
  selectedId: null,
  checked: new Set(),
  appearance: null,
  firstPaintMs: null,
  scanMs: null,
  pending: null,
  activeJob: null,
  // Datos que se calculan en segundo plano, sin frenar la carga inicial.
  sizes: new Map(),
  lastUsed: new Map(),
  sizesStatus: "idle",
  filters: { publisher: "", date: "", size: "" },
  queue: [],
  queueRunning: false,
  queueCancelRequested: false,
  queueRestore: true,
  queueKeep: true,
  queueMarkSig: "",
  queueMessage: null,
  history: null,
  leftoversMsg: null,
  update: null,
  version: "",
  diskSelectedId: null,
};

const MB = 1024 * 1024;
const GB = 1024 * MB;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let rowEls = new Map();
let listViewportEl = null;
let renderedStart = -1;
let renderedEnd = -1;
let scrollRaf = 0;
let pollTimer = 0;

const iconTargets = new Map();
const iconCache = new Map();
const iconPending = new Set();
const iconQueue = new Set();
let iconTimer = 0;

const collator = new Intl.Collator(lang === "en" ? "en" : "es", { sensitivity: "base", numeric: true });

/* ---------------- utilidades ---------------- */

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function fmtMs(v) {
  return v == null ? "—" : v.toFixed(1) + " ms";
}

function fmtSize(kb) {
  if (kb == null) return "—";
  if (kb < 1024) return kb + " KB";
  const mb = kb / 1024;
  if (mb < 1024) return mb.toFixed(1) + " MB";
  return (mb / 1024).toFixed(2) + " GB";
}

function fmtDate(d) {
  if (!d) return "—";
  const [y, m, day] = d.split("-");
  return `${day}/${m}/${y}`;
}

function fmtElapsed(ms) {
  const s = (Math.max(0, ms || 0) / 1000).toFixed(1);
  return (lang === "en" ? s : s.replace(".", ",")) + " s";
}

/** Formatea bytes del tamano real en disco. */
function fmtBytes(bytes) {
  if (bytes == null) return "—";
  if (bytes < MB) return Math.max(1, Math.round(bytes / 1024)) + " KB";
  if (bytes < GB) return (bytes / MB).toFixed(1) + " MB";
  return (bytes / GB).toFixed(2) + " GB";
}

function pad2(n) {
  return String(n).padStart(2, "0");
}

function fmtShortDate(ms) {
  if (ms == null) return "—";
  const d = new Date(ms);
  return `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)}/${d.getFullYear()}`;
}

function fmtDateTime(ms) {
  if (ms == null) return "—";
  const d = new Date(ms);
  return `${fmtShortDate(ms)} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** "hoy", "ayer", "hace 5 días"... o la fecha si es antiguo. */
function fmtLastUsed(ms) {
  if (ms == null) return t("Sin datos");
  const diff = Date.now() - ms;
  if (diff < 0) return fmtShortDate(ms);
  const days = Math.floor(diff / 86400000);
  if (days < 1) return t("hoy");
  if (days === 1) return t("ayer");
  if (days < 30) return t("hace {n} días", { n: days });
  if (days < 365) return t("hace {n} meses", { n: Math.floor(days / 30) });
  return fmtShortDate(ms);
}

function hashHue(str) {
  let h = 0;
  for (let i = 0; i < str.length; i++) h = (h * 31 + str.charCodeAt(i)) >>> 0;
  return h % 360;
}

function letterOf(name) {
  const m = name.match(/[\p{L}\p{N}]/u);
  return m ? m[0].toUpperCase() : "?";
}

function chip(el, value, fast) {
  el.innerHTML = `<strong>${value}</strong>`;
  el.classList.toggle("fast", !!fast);
}

/* ---------------- iconos (carga diferida) ---------------- */

const iconObserver = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      iconObserver.unobserve(entry.target);
      const id = entry.target.dataset.iconId;
      if (id) requestIcon(id);
    }
  },
  { rootMargin: "160px 0px" }
);

function requestIcon(id) {
  if (!tauriInvoke || iconCache.has(id) || iconPending.has(id)) return;
  iconPending.add(id);
  iconQueue.add(id);
  if (!iconTimer) iconTimer = setTimeout(flushIcons, 30);
}

async function flushIcons() {
  iconTimer = 0;
  const ids = [...iconQueue];
  iconQueue.clear();
  if (!ids.length) return;
  try {
    const res = await tauriInvoke("get_icons", { ids });
    for (const r of res) {
      iconPending.delete(r.id);
      iconCache.set(r.id, r.data_url || null);
      if (r.data_url) applyIcon(r.id, r.data_url);
    }
  } catch (e) {
    for (const id of ids) iconPending.delete(id);
  }
}

function setIconImage(el, url) {
  if (el.classList.contains("has-img")) return;
  el.classList.add("has-img");
  el.innerHTML = `<img src="${url}" alt="" draggable="false">`;
}

function applyIcon(id, url) {
  const row = rowEls.get(id);
  if (row) {
    const el = row.querySelector("[data-icon-id]");
    if (el) setIconImage(el, url);
  }
  if (state.selectedId === id) {
    const el = detailEl.querySelector("[data-icon-id]");
    if (el) setIconImage(el, url);
  }
  if (state.diskSelectedId === id) {
    const el = modalRootEl.querySelector("#disk-detail [data-icon-id]");
    if (el) setIconImage(el, url);
  }
}

function registerIconTarget(id, el) {
  let set = iconTargets.get(id);
  if (!set) {
    set = new Set();
    iconTargets.set(id, set);
  }
  set.add(el);
  if (!iconCache.has(id)) iconObserver.observe(el);
}

function clearIconTargets() {
  for (const set of iconTargets.values()) {
    for (const el of set) iconObserver.unobserve(el);
  }
  iconTargets.clear();
}

/* ---------------- orden ---------------- */

/** Tamano en bytes: el real medido en disco o, si no hay, el declarado por la app. */
function sizeBytes(a) {
  if (state.sizes.has(a.id)) return state.sizes.get(a.id);
  return a.estimated_size_kb != null ? a.estimated_size_kb * 1024 : null;
}

function isMissing(key, a) {
  if (key === "publisher") return !a.publisher;
  if (key === "date") return !a.install_date;
  if (key === "size") return sizeBytes(a) == null;
  if (key === "usage") return state.lastUsed.get(a.id) == null;
  return false;
}

/** Compara dos valores presentes (los faltantes se tratan aparte). */
function compareBy(key, a, b) {
  if (key === "name") return collator.compare(a.name, b.name);
  if (key === "publisher") return collator.compare(a.publisher, b.publisher);
  if (key === "date") {
    const da = a.install_date;
    const db = b.install_date;
    return da < db ? -1 : da > db ? 1 : 0;
  }
  if (key === "size") return sizeBytes(a) - sizeBytes(b);
  if (key === "usage") return state.lastUsed.get(a.id) - state.lastUsed.get(b.id);
  return 0;
}

function sortApps(list) {
  const dir = state.sortDir === "asc" ? 1 : -1;
  const key = state.sortKey;
  // El orden se hereda de la copia; los faltantes quedan siempre al final.
  return list.slice().sort((a, b) => {
    const ma = isMissing(key, a);
    const mb = isMissing(key, b);
    if (ma !== mb) return ma ? 1 : -1;
    if (!ma) {
      const c = compareBy(key, a, b);
      if (c !== 0) return c < 0 ? -dir : dir;
    }
    return collator.compare(a.name, b.name);
  });
}

function updateSortUi() {
  for (const btn of rowHeadEl.querySelectorAll(".sort-btn")) {
    const active = btn.dataset.sort === state.sortKey;
    btn.setAttribute("aria-sort", active ? (state.sortDir === "asc" ? "ascending" : "descending") : "none");
  }
}

/* ---------------- lista virtualizada ---------------- */

function matchesQuery(a, q) {
  if (!q) return true;
  return (
    a.name.toLowerCase().includes(q) ||
    (a.publisher || "").toLowerCase().includes(q) ||
    (a.version || "").toLowerCase().includes(q)
  );
}

function iconMarkup(a, cls) {
  const hue = hashHue(a.name);
  const cached = iconCache.get(a.id);
  const inner = cached
    ? `<img src="${cached}" alt="" draggable="false">`
    : `<span class="letter">${esc(letterOf(a.name))}</span>`;
  return `<div class="${cls}${cached ? " has-img" : ""}" data-icon-id="${esc(a.id)}" style="--h:${hue}">${inner}</div>`;
}

function rowHtml(a, index) {
  const sel = a.id === state.selectedId;
  const on = state.checked.has(a.id);
  const queued = isQueued(a.id);
  return (
    `<div class="row item${sel ? " is-selected" : ""}${on ? " is-checked" : ""}${queued ? " is-queued" : ""}" role="option" aria-selected="${sel}" data-id="${esc(a.id)}" style="top:${LIST_PAD + index * ROW_H}px">` +
    `<div class="col col-check"><input type="checkbox" class="row-check" data-check="${esc(a.id)}"${on ? " checked" : ""} tabindex="-1" aria-label="${esc(t("Seleccionar {name} para la cola", { name: a.name }))}"></div>` +
    `<div class="col col-name">${iconMarkup(a, "app-icon")}<span class="item-name">${esc(a.name)}</span><span class="q-mark"${queued ? "" : " hidden"}>${esc(t("En cola"))}</span></div>` +
    `<div class="col col-publisher">${esc(a.publisher || "—")}</div>` +
    `<div class="col col-version">${esc(a.version || "—")}</div>` +
    `<div class="col col-date">${esc(fmtDate(a.install_date))}</div>` +
    `<div class="col col-usage">${esc(fmtLastUsed(state.lastUsed.get(a.id)))}</div>` +
    `<div class="col col-size">${esc(sizeBytes(a) != null ? fmtBytes(sizeBytes(a)) : "—")}</div>` +
    `<div class="col col-kind"><span class="badge ${esc(a.kind)}">${esc(a.kind.toUpperCase())}</span></div>` +
    `</div>`
  );
}

function ensureViewport() {
  if (listViewportEl && listViewportEl.isConnected) return;
  listViewportEl = document.createElement("div");
  listViewportEl.className = "list-viewport";
  listEl.replaceChildren(listViewportEl);
}

/** Dibuja solo las filas que caen en la ventana visible (mas un margen). */
function renderWindow(force) {
  const total = state.filtered.length;
  ensureViewport();
  if (!total) {
    renderedStart = -1;
    renderedEnd = -1;
    clearIconTargets();
    listViewportEl.replaceChildren();
    rowEls = new Map();
    return;
  }

  const viewH = listEl.clientHeight || 600;
  const scrollTop = listEl.scrollTop;
  const first = Math.max(0, Math.floor((scrollTop - LIST_PAD) / ROW_H) - OVERSCAN);
  const last = Math.min(total, Math.ceil((scrollTop + viewH - LIST_PAD) / ROW_H) + OVERSCAN);
  if (!force && first === renderedStart && last === renderedEnd) return;
  renderedStart = first;
  renderedEnd = last;

  clearIconTargets();
  let html = "";
  for (let i = first; i < last; i++) html += rowHtml(state.filtered[i], i);
  listViewportEl.innerHTML = html;

  rowEls = new Map();
  for (const row of listViewportEl.children) rowEls.set(row.dataset.id, row);
  for (const el of listViewportEl.querySelectorAll("[data-icon-id]")) {
    registerIconTarget(el.dataset.iconId, el);
  }
}

function installAgeDays(dateStr) {
  const [y, m, d] = dateStr.split("-").map(Number);
  if (!y || !m || !d) return null;
  const t = new Date(y, m - 1, d).getTime();
  return (Date.now() - t) / 86400000;
}

/** Aplica los filtros de editor, fecha y tamano. */
function matchesFilters(a) {
  const f = state.filters;
  if (f.publisher && (a.publisher || "") !== f.publisher) return false;
  if (f.date) {
    if (!a.install_date) {
      if (f.date !== "none") return false;
    } else {
      if (f.date === "none") return false;
      const days = installAgeDays(a.install_date);
      if (days == null) return false;
      if (f.date === "old") {
        if (days <= 365) return false;
      } else if (days > Number(f.date)) return false;
    }
  }
  if (f.size) {
    const b = sizeBytes(a);
    if (f.size === "none") {
      if (b != null) return false;
    } else {
      if (b == null) return false;
      if (f.size === "small" && b >= 100 * MB) return false;
      if (f.size === "medium" && (b < 100 * MB || b >= GB)) return false;
      if (f.size === "large" && b < GB) return false;
    }
  }
  return true;
}

function hasActiveFilters() {
  const f = state.filters;
  return !!(f.publisher || f.date || f.size || state.filter !== "all" || searchEl.value.trim());
}

function updateFilterUi() {
  fPublisher.value = state.filters.publisher;
  fDate.value = state.filters.date;
  fSize.value = state.filters.size;
  fPublisher.classList.toggle("is-active", !!state.filters.publisher);
  fDate.classList.toggle("is-active", !!state.filters.date);
  fSize.classList.toggle("is-active", !!state.filters.size);
  filterClear.hidden = !hasActiveFilters();
}

function renderList(resetScroll) {
  const q = searchEl.value.trim().toLowerCase();
  const filtered = state.apps.filter(
    (a) =>
      (state.filter === "all" || a.kind === state.filter) &&
      matchesQuery(a, q) &&
      matchesFilters(a)
  );
  state.filtered = sortApps(filtered);

  ensureViewport();
  listViewportEl.style.height = state.filtered.length * ROW_H + LIST_PAD * 2 + "px";
  emptyEl.hidden = state.filtered.length !== 0;

  if (resetScroll) listEl.scrollTop = 0;
  renderedStart = -1;
  renderedEnd = -1;
  renderWindow(true);

  const totalBytes = state.filtered.reduce((sum, a) => sum + (sizeBytes(a) || 0), 0);
  chip(chipCount, t("{n} de {total} apps", { n: state.filtered.length, total: state.apps.length }));
  chip(chipSize, t("Tamaño: {v}", { v: fmtBytes(totalBytes) }));
  updateFilterUi();

  if (state.firstPaintMs != null) {
    chip(chipVisible, t("Visible en {v}", { v: fmtMs(state.firstPaintMs) }), state.firstPaintMs < 100);
  }

  // Si el filtro deja fuera la app seleccionada, se limpia el detalle.
  if (state.selectedId && !state.filtered.some((a) => a.id === state.selectedId)) {
    state.selectedId = null;
    renderDetail(null);
  }
  updateCheckedUi();
}

function ensureVisible(index) {
  const top = LIST_PAD + index * ROW_H;
  const bottom = top + ROW_H;
  const viewTop = listEl.scrollTop;
  const viewH = listEl.clientHeight;
  let target = viewTop;
  if (top < viewTop + LIST_PAD) target = top - LIST_PAD;
  else if (bottom > viewTop + viewH - LIST_PAD) target = bottom - viewH + LIST_PAD;
  if (target !== viewTop) {
    listEl.scrollTop = Math.max(0, target);
    renderWindow(false);
  }
}

function syncSelection() {
  for (const [id, el] of rowEls) {
    const sel = id === state.selectedId;
    el.classList.toggle("is-selected", sel);
    el.setAttribute("aria-selected", String(sel));
  }
}

/* ---------------- panel de detalles ---------------- */

function emptyDetailHtml() {
  return (
    `<div class="detail-empty">` +
    `<div class="empty-glyph"><div class="plate"></div><div class="plate"></div></div>` +
    `<p class="empty-title">${esc(t("Elige una aplicación"))}</p>` +
    `<p class="empty-text">${esc(t("Haz clic en una fila o usa las flechas del teclado para ver su versión, editor, tamaño, ubicación y comando de desinstalación."))}</p>` +
    `</div>`
  );
}

function badge(text, cls) {
  return `<span class="badge ${cls || ""}">${esc(text)}</span>`;
}

function metaItem(label, value, opts = {}) {
  const cls = ["meta-item", opts.span ? "span-2" : "", opts.mono ? "mono" : "", opts.muted ? "muted" : ""]
    .filter(Boolean)
    .join(" ");
  const ddCls = [opts.mono ? "mono" : "", opts.muted ? "muted" : ""].join(" ").trim() || "value";
  const dd = `<dd class="${ddCls}">${esc(value)}</dd>`;
  const body = opts.action ? `<div class="meta-with-action">${dd}${opts.action}</div>` : dd;
  return `<div class="${cls}"><dt>${esc(label)}</dt>${body}</div>`;
}

const TRASH_SVG =
  `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.5h10M6.2 4.5V3.2h3.6v1.3M4.4 4.5l.5 8.1h6.2l.5-8.1M6.6 7v3.4M9.4 7v3.4" /></svg>`;
const QUEUE_SVG = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h7" /></svg>`;
const FOLDER_SVG =
  `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4.2a1 1 0 0 1 1-1h3.1l1.3 1.5H13a1 1 0 0 1 1 1v5.6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z" /><path d="M2.4 6.7h11.2" /></svg>`;

function folderButton(app, target, label) {
  return (
    `<button class="icon-mini path-btn" type="button" data-action="open-path" data-id="${esc(app.id)}" data-target="${target}" title="${esc(label)}" aria-label="${esc(label)}">${FOLDER_SVG}</button>`
  );
}

/** Contenido HTML de la ficha de una app. Se usa en el panel lateral y en el de disco. */
function detailInnerHtml(app) {
  const badges = [];
  const queued = isQueued(app.id);
  badges.push(app.removable ? badge(t("Se puede desinstalar"), "good") : badge(t("Protegida por el sistema"), "warn"));
  badges.push(badge(app.kind === "msi" ? "MSI" : "EXE", app.kind));
  badges.push(badge(app.hive === "HKLM" ? t("Todos los usuarios") : t("Solo este usuario")));
  if (app.quiet_uninstall_string || app.kind === "msi") badges.push(badge(t("Desinstalación silenciosa"), "good"));
  if (queued) badges.push(badge(t("En cola"), "queue"));

  const action = app.removable
    ? (queued
        ? `<button class="btn" type="button" disabled title="${esc(t("Ya está en la cola de desinstalación"))}">${QUEUE_SVG}${esc(t("En cola"))}</button>`
        : `<button class="btn danger" type="button" data-action="uninstall" data-id="${esc(app.id)}">${TRASH_SVG}${esc(t("Desinstalar"))}</button>` +
          `<button class="btn" type="button" data-action="queue" data-id="${esc(app.id)}" title="${esc(t("Agregar a la cola de desinstalación"))}">${QUEUE_SVG}${esc(t("Cola"))}</button>`)
    : `<button class="btn danger" type="button" disabled>${esc(t("No se puede desinstalar"))}</button>`;

  const realBytes = state.sizes.get(app.id);
  const realText =
    realBytes != null ? fmtBytes(realBytes) : state.sizesStatus === "done" ? t("No medible") : t("Midiendo…");
  const lastUsed = state.lastUsed.get(app.id);

  const installAction = app.install_location
    ? folderButton(app, "install", t("Abrir carpeta"))
    : "";
  const uninstallerAction =
    app.uninstall_string && app.kind !== "msi" ? folderButton(app, "uninstaller", t("Abrir ubicación")) : "";

  return (
    `<div class="detail-inner">` +
    `<div class="stage">` +
    `<div class="stage-glow"></div>` +
    `<div class="stage-card">` +
    `<div class="stage-plate"></div>` +
    iconMarkup(app, "stage-icon") +
    `</div>` +
    `</div>` +
    `<h2 class="d-name">${esc(app.name)}</h2>` +
    (app.publisher ? `<p class="d-pub">${esc(app.publisher)}</p>` : "") +
    `<div class="d-badges">${badges.join("")}</div>` +
    `<div class="d-actions">${action}</div>` +
    `<dl class="d-meta">` +
    metaItem(t("Versión"), app.version || t("Sin datos"), { muted: !app.version }) +
    metaItem(t("Instalado"), app.install_date ? fmtDate(app.install_date) : t("Sin datos"), { muted: !app.install_date }) +
    metaItem(t("Último uso"), fmtLastUsed(lastUsed), { muted: lastUsed == null }) +
    metaItem(t("Tamaño en disco"), realText, { muted: realBytes == null }) +
    metaItem(t("Tamaño declarado"), app.estimated_size_kb != null ? fmtSize(app.estimated_size_kb) : t("Sin datos"), { muted: app.estimated_size_kb == null }) +
    metaItem(t("Arquitectura"), t("{n} bits", { n: app.registry_view })) +
    metaItem(t("Ámbito"), app.hive === "HKLM" ? t("Todos los usuarios") : t("Solo este usuario")) +
    metaItem(t("Origen"), app.windows_installer ? t("Windows Installer") : t("Programa propio")) +
    metaItem(t("Ubicación"), app.install_location || t("No declarada"), { span: true, mono: true, muted: !app.install_location, action: installAction }) +
    metaItem(t("Comando de desinstalación"), app.uninstall_string || t("No disponible"), { span: true, mono: true, muted: !app.uninstall_string, action: uninstallerAction }) +
    `</dl>` +
    `</div>`
  );
}

function renderDetail(app) {
  if (!app) {
    detailEl.innerHTML = emptyDetailHtml();
    return;
  }

  detailEl.innerHTML = detailInnerHtml(app);

  const iconEl = detailEl.querySelector("[data-icon-id]");
  if (iconEl) registerIconTarget(app.id, iconEl);

  attachTilt(detailEl);

  if (!reduceMotion.matches) {
    const inner = detailEl.querySelector(".detail-inner");
    inner.animate(
      [
        { opacity: 0, transform: "translateY(8px) scale(0.985)" },
        { opacity: 1, transform: "none" },
      ],
      { duration: 240, easing: "cubic-bezier(0.23, 1, 0.32, 1)" }
    );
  }
}

/* Efecto 3D: la tarjeta del icono sigue apenas al puntero con suavizado. */
function attachTilt(root) {
  if (!root) return;
  const stage = root.querySelector(".stage");
  const card = root.querySelector(".stage-card");
  if (!stage || !card) return;

  let tx = 0, ty = 0, cx = 0, cy = 0, raf = 0;
  const enabled = () => finePointer.matches && !reduceMotion.matches;

  const tick = () => {
    cx += (tx - cx) * 0.16;
    cy += (ty - cy) * 0.16;
    const settled = Math.abs(tx - cx) < 0.002 && Math.abs(ty - cy) < 0.002;
    if (settled) {
      cx = tx;
      cy = ty;
    }
    if (tx === 0 && ty === 0 && settled) {
      card.style.transform = "";
    } else {
      card.style.transform = `rotateX(${(-cy * 7).toFixed(2)}deg) rotateY(${(cx * 9).toFixed(2)}deg)`;
    }
    raf = settled ? 0 : requestAnimationFrame(tick);
  };

  const kick = () => {
    if (!raf && enabled()) raf = requestAnimationFrame(tick);
  };

  stage.addEventListener("pointermove", (e) => {
    if (!enabled()) return;
    const r = stage.getBoundingClientRect();
    tx = Math.max(-1, Math.min(1, ((e.clientX - r.left) / r.width - 0.5) * 2));
    ty = Math.max(-1, Math.min(1, ((e.clientY - r.top) / r.height - 0.5) * 2));
    kick();
  });
  stage.addEventListener("pointerleave", () => {
    tx = 0;
    ty = 0;
    kick();
  });
}

function selectApp(id, opts = {}) {
  if (state.selectedId === id && !opts.force) return;
  state.selectedId = id;
  if (opts.scroll) {
    const idx = state.filtered.findIndex((a) => a.id === id);
    if (idx >= 0) ensureVisible(idx);
  }
  syncSelection();
  const app = state.apps.find((a) => a.id === id) || null;
  renderDetail(app);
}

/* ---------------- seleccion multiple y envio a la cola ---------------- */

function updateCheckedUi() {
  const count = state.checked.size;
  queueSelectedBtn.hidden = count === 0;
  queueSelectedBtn.textContent = t("Enviar a cola ({n})", { n: count });
  queueSelectedBtn.disabled = count === 0;
  const visible = state.filtered;
  const visibleChecked = visible.reduce((n, a) => n + (state.checked.has(a.id) ? 1 : 0), 0);
  checkAll.checked = visible.length > 0 && visibleChecked === visible.length;
  checkAll.indeterminate = visibleChecked > 0 && visibleChecked < visible.length;
  checkAll.disabled = visible.length === 0;
}

function syncChecked() {
  for (const [id, el] of rowEls) {
    const on = state.checked.has(id);
    el.classList.toggle("is-checked", on);
    const cb = el.querySelector(".row-check");
    if (cb && cb.checked !== on) cb.checked = on;
  }
  updateCheckedUi();
}

function setChecked(id, on) {
  if (on) state.checked.add(id);
  else state.checked.delete(id);
  syncChecked();
}

function setCheckedMany(ids, on) {
  for (const id of ids) {
    if (on) state.checked.add(id);
    else state.checked.delete(id);
  }
  syncChecked();
}

async function sendCheckedToQueue() {
  if (!tauriInvoke || !state.checked.size) return;
  const apps = state.apps.filter((a) => state.checked.has(a.id) && a.removable);
  if (!apps.length) {
    state.queueMessage = t("Las aplicaciones marcadas están protegidas por el sistema y no se pueden desinstalar.");
    renderQueueModal();
    return;
  }
  let added = 0;
  let skipped = 0;
  let failed = 0;
  let selfSkipped = 0;
  for (const app of apps) {
    if (state.queue.some((q) => q.appId === app.id && q.status === "pending")) {
      skipped++;
      continue;
    }
    try {
      const plan = await tauriInvoke("uninstall_plan", { appId: app.id });
      if (plan.self_uninstall) {
        selfSkipped++;
        continue;
      }
      state.queue.push({
        appId: app.id,
        name: app.name,
        publisher: app.publisher || "",
        plan,
        silent: plan.silent_available,
        restorePoint: state.queueRestore,
        status: "pending",
        message: "",
        elapsed_ms: 0,
        leftovers: [],
        job: null,
      });
      added++;
    } catch (e) {
      failed++;
    }
  }
  state.checked.clear();
  syncChecked();
  const parts = [];
  if (added) parts.push(t("{n} app(s) enviadas a la cola.", { n: added }));
  if (skipped) parts.push(t("{n} ya estaban en la cola.", { n: skipped }));
  if (failed) parts.push(t("{n} no se pudieron agregar.", { n: failed }));
  if (selfSkipped) parts.push(t("UnRUSTaller no se puede enviar a la cola: desinstálala desde su ficha."));
  state.queueMessage = parts.join(" ") || null;
  updateQueueBadge();
  // La ventana de la cola no se abre al agregar: solo con el boton Cola.
  if (!added) renderQueueModal();
}

/* ---------------- copiar datos (clic derecho) ---------------- */

function appCopyText(app) {
  const real = state.sizes.get(app.id);
  return [
    `${t("Nombre: ")}${app.name}`,
    `${t("Editor: ")}${app.publisher || "—"}`,
    `${t("Versión: ")}${app.version || "—"}`,
    `${t("Instalado: ")}${app.install_date ? fmtDate(app.install_date) : "—"}`,
    `${t("Último uso: ")}${fmtLastUsed(state.lastUsed.get(app.id))}`,
    `${t("Tamaño en disco: ")}${real != null ? fmtBytes(real) : "—"}`,
    `${t("Tamaño declarado: ")}${app.estimated_size_kb != null ? fmtSize(app.estimated_size_kb) : "—"}`,
    `${t("Tipo: ")}${(app.kind || "").toUpperCase()}`,
    `${t("Arquitectura: ")}${t("{n} bits", { n: app.registry_view })}`,
    `${t("Ámbito: ")}${app.hive === "HKLM" ? t("Todos los usuarios") : t("Solo este usuario")}`,
    `${t("Origen: ")}${app.windows_installer ? t("Windows Installer") : t("Programa propio")}`,
    `${t("Ubicación: ")}${app.install_location || "—"}`,
    `${t("Comando de desinstalación: ")}${app.uninstall_string || "—"}`,
  ].join("\n");
}

function copyText(text) {
  const fallback = () => {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.left = "-9999px";
    ta.style.top = "0";
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    try {
      document.execCommand("copy");
    } catch (e) {
      /* sin portapapeles */
    }
    ta.remove();
  };
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(text).catch(fallback);
  } else {
    fallback();
  }
}

function hideCtxMenu() {
  ctxMenuEl.hidden = true;
  ctxMenuEl.innerHTML = "";
  ctxMenuEl._items = null;
}

function showCtxMenu(x, y, items) {
  ctxMenuEl.innerHTML = items
    .map(
      (it, i) =>
        `<button class="ctx-item" type="button" role="menuitem" data-ctx="${i}">${esc(it.label)}${it.hint ? `<small>${esc(it.hint)}</small>` : ""}</button>`
    )
    .join("");
  ctxMenuEl._items = items;
  ctxMenuEl.hidden = false;
  const r = ctxMenuEl.getBoundingClientRect();
  const left = Math.max(8, Math.min(x, window.innerWidth - r.width - 8));
  const top = Math.max(8, Math.min(y, window.innerHeight - r.height - 8));
  ctxMenuEl.style.left = left + "px";
  ctxMenuEl.style.top = top + "px";
}

function openRowCtxMenu(app, x, y) {
  const items = [];
  const checkedApps = state.checked.size ? state.apps.filter((a) => state.checked.has(a.id)) : [];
  if (checkedApps.length > 1 || (checkedApps.length === 1 && state.checked.has(app.id))) {
    items.push({
      label: t("Copiar seleccionados"),
      hint: String(checkedApps.length),
      run: () => copyText(checkedApps.map(appCopyText).join("\n\n")),
    });
  }
  items.push({ label: t("Copiar datos del programa"), run: () => copyText(appCopyText(app)) });
  showCtxMenu(x, y, items);
}

/* ---------------- desinstalacion ---------------- */

const X_SVG = `<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7m0-7l-7 7" /></svg>`;
const SHIELD_SVG = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 1.8l5 1.9v3.6c0 3.2-2 5.5-5 6.9-3-1.4-5-3.7-5-6.9V3.7l5-1.9z" /><path d="M5.8 8l1.6 1.6 3-3.2" /></svg>`;

function showModalMessage(title, message) {
  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head">` +
    `<h2 class="modal-title" id="modal-title">${esc(title)}</h2>` +
    `<button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button>` +
    `</div>` +
    `<p class="modal-sub">${esc(message)}</p>` +
    `<div class="modal-actions"><button class="btn primary" data-modal-close type="button">${esc(t("Cerrar"))}</button></div>` +
    `</div>`;
  const b = modalRootEl.querySelector(".modal-actions .btn");
  if (b) b.focus();
}

function closeModal() {
  clearTimeout(pollTimer);
  pollTimer = 0;
  modalRootEl.hidden = true;
  modalRootEl.innerHTML = "";
  hideCtxMenu();
  state.pending = null;
  state.leftoversMsg = null;
  state.queueMessage = null;
  state.history = null;
  state.diskSelectedId = null;
  if (state.activeJob && state.activeJob.status !== "running") state.activeJob = null;
}

/** Abre el Explorador en la carpeta de la app o en su desinstalador. */
async function openAppPath(appId, target) {
  if (!tauriInvoke) return;
  try {
    await tauriInvoke("open_app_path", { appId, target });
  } catch (err) {
    showModalMessage(t("No se pudo abrir la carpeta"), tr(String(err)));
  }
}

function commandFor(pending, silent) {
  if (!pending) return "";
  const plan = pending.plan;
  return silent ? plan.silent_command || plan.command : plan.command;
}

function renderConfirmModal(app, plan) {
  state.pending = { app, plan };
  const silentAvailable = plan.silent_available;
  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head">` +
    `<div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Desinstalar"))} ${esc(app.name)}</h2>` +
    `<p class="modal-sub">${esc(app.publisher || t("Editor desconocido"))}${app.version ? " · " + esc(app.version) : ""}</p>` +
    `</div>` +
    `<button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button>` +
    `</div>` +
    (plan.files_missing
      ? `<p class="modal-sub modal-lead">${esc(t("No se encontraron los archivos de esta aplicación en el disco. Se procederá a borrar su clave del registro para que deje de aparecer en la lista. ¿Quieres continuar?"))}</p>`
      : `<p class="modal-sub modal-lead">${esc(t("Se ejecutará el desinstalador de la aplicación y se quitará del equipo."))}</p>` +
        `<pre class="modal-cmd" id="modal-cmd">${esc(commandFor(state.pending, silentAvailable))}</pre>`) +
    (plan.requires_elevation
      ? `<p class="modal-note">${SHIELD_SVG}<span>${esc(t("Se pedirá permiso de administrador. Acepta el aviso de Windows para continuar."))}</span></p>`
      : "") +
    (plan.files_missing
      ? ""
      : silentAvailable
        ? `<label class="modal-check"><input type="checkbox" id="modal-silent" checked>` +
          `<span>${esc(t("Desinstalación silenciosa"))}<small>${esc(t("Sin ventanas del desinstalador. Recomendado."))}</small></span></label>`
        : `<p class="modal-note"><span>${esc(t("Esta aplicación no declara desinstalación silenciosa. Se abrirá su desinstalador."))}</span></p>`) +
    (plan.files_missing
      ? ""
      : `<label class="modal-check"><input type="checkbox" id="modal-restore">` +
        `<span>${esc(t("Crear un punto de restauración antes"))}<small>${esc(t("Opcional. Requiere administrador. Windows limita a un punto cada 24 horas."))}</small></span></label>`) +
    `<div class="modal-actions">` +
    `<button class="btn" data-modal-close type="button">${esc(t("Cancelar"))}</button>` +
    (plan.files_missing
      ? `<button class="btn danger" id="modal-confirm" type="button">${esc(t("Borrar clave del registro"))}</button>`
      : `<button class="btn primary" id="modal-confirm" type="button">${esc(t("Desinstalar"))}</button>`) +
    `</div>` +
    `</div>`;
  const cancel = modalRootEl.querySelector(".modal-actions .btn");
  if (cancel) cancel.focus();
}

async function openUninstall(app) {
  if (!tauriInvoke) return;
  try {
    const plan = await tauriInvoke("uninstall_plan", { appId: app.id });
    if (plan.self_uninstall) renderSelfConfirmModal(app, plan);
    else renderConfirmModal(app, plan);
  } catch (err) {
    showModalMessage(t("No se puede desinstalar"), tr(String(err)));
  }
}

/* Desinstalacion de la propia app: no se puede ejecutar su desinstalador
   mientras UnRUSTaller sigue abierta. La app se cierra y un ayudante abre
   el desinstalador cuando el proceso ya no existe. */
function renderSelfConfirmModal(app, plan) {
  state.pending = { app, plan, self: true };
  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head">` +
    `<div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Desinstalar"))} ${esc(app.name)}</h2>` +
    `<p class="modal-sub">${esc(app.publisher || t("Editor desconocido"))}${app.version ? " · " + esc(app.version) : ""} · ${esc(t("Es la propia aplicación"))}</p>` +
    `</div>` +
    `<button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button>` +
    `</div>` +
    `<p class="modal-sub modal-lead">${esc(t("UnRUSTaller no puede quitarse mientras sigue abierta: su ejecutable está en uso."))}</p>` +
    `<p class="modal-note"><span>${esc(t("Al confirmar, la ventana se cerrará y se abrirá el desinstalador oficial de UnRUSTaller. Completa la desinstalación en esa ventana."))}</span></p>` +
    (plan.requires_elevation
      ? `<p class="modal-note">${SHIELD_SVG}<span>${esc(t("Se pedirá permiso de administrador."))}</span></p>`
      : "") +
    `<div class="modal-actions">` +
    `<button class="btn" data-modal-close type="button">${esc(t("Cancelar"))}</button>` +
    `<button class="btn danger" id="modal-confirm-self" type="button">${esc(t("Desinstalar y cerrar"))}</button>` +
    `</div>` +
    `</div>`;
  const cancel = modalRootEl.querySelector(".modal-actions .btn");
  if (cancel) cancel.focus();
}

async function startSelfUninstall() {
  const pending = state.pending;
  if (!pending || !tauriInvoke) return;
  const btn = document.getElementById("modal-confirm-self");
  if (btn) btn.disabled = true;
  try {
    await tauriInvoke("start_self_uninstall", { appId: pending.app.id });
    modalRootEl.innerHTML =
      `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
      `<div class="modal-head"><div>` +
      `<h2 class="modal-title" id="modal-title">${esc(t("Cerrando UnRUSTaller"))}</h2>` +
      `<p class="modal-sub">${esc(t("La ventana se cierra y se abre el desinstalador. Termina la desinstalación en esa ventana."))}</p>` +
      `</div></div></div>`;
  } catch (err) {
    showModalMessage(t("No se pudo iniciar"), tr(String(err)));
  }
}

async function startUninstall() {
  const pending = state.pending;
  if (!pending) return;
  const silentEl = document.getElementById("modal-silent");
  const silent = !!(silentEl && silentEl.checked);
  const restoreEl = document.getElementById("modal-restore");
  const restorePoint = !!(restoreEl && restoreEl.checked);
  const btn = document.getElementById("modal-confirm");
  if (btn) btn.disabled = true;
  try {
    state.leftoversMsg = null;
    const job = await tauriInvoke("start_uninstall", { appId: pending.app.id, silent, restorePoint });
    state.pending = null;
    state.activeJob = job;
    renderProgressModal(job);
    pollJob(job.id);
  } catch (err) {
    showModalMessage(t("No se pudo iniciar"), tr(String(err)));
  }
}

function renderProgressModal(job) {
  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head">` +
    `<div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Desinstalando"))} ${esc(job.app_name)}</h2>` +
    `<p class="modal-sub" id="job-status">${esc(tr(job.message))}</p>` +
    `</div>` +
    `<button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button>` +
    `</div>` +
    `<div class="progress" id="job-progress"><div class="progress-bar"></div></div>` +
    `<div class="job-meta">` +
    `<span class="job-elapsed" id="job-elapsed">${esc(fmtElapsed(0))}</span>` +
    (job.silent ? badge(t("Silenciosa"), "good") : badge(t("Con interfaz"))) +
    (job.elevated ? badge(t("Permisos de administrador"), "warn") : "") +
    (job.restore_point
      ? badge(
          job.restore_note && job.restore_note.indexOf("Punto de restauración creado") === 0
            ? t("Punto de restauración")
            : t("Punto de restauración falló"),
          job.restore_note && job.restore_note.indexOf("Punto de restauración creado") === 0 ? "good" : "warn"
        )
      : "") +
    `</div>` +
    `<pre class="modal-cmd">${esc(job.command)}</pre>` +
    `<div class="modal-actions" id="job-actions"></div>` +
    `</div>`;
  updateProgressModal(job);
}

function updateProgressModal(job) {
  const status = document.getElementById("job-status");
  if (!status) return;
  status.textContent = tr(job.message);

  const elapsed = document.getElementById("job-elapsed");
  if (elapsed) elapsed.textContent = fmtElapsed(job.elapsed_ms);

  const running = job.status === "running";
  const prog = document.getElementById("job-progress");
  if (prog) {
    prog.classList.toggle("is-done", !running);
    prog.classList.toggle("is-success", job.status === "success");
    prog.classList.toggle("is-failed", job.status === "failed");
    prog.classList.toggle("is-cancelled", job.status === "cancelled" || job.status === "incomplete");
  }

  const title = document.getElementById("modal-title");
  if (title) {
    if (running) title.textContent = `${t("Desinstalando")} ${job.app_name}`;
    else if (job.status === "success") title.textContent = `${job.app_name} ${t("se desinstaló")}`;
    else if (job.status === "cancelled") title.textContent = t("Desinstalación cancelada");
    else if (job.status === "incomplete") title.textContent = t("Desinstalación incompleta");
    else title.textContent = t("No se pudo desinstalar {name}", { name: job.app_name });
  }

  const actions = document.getElementById("job-actions");
  if (actions && actions.dataset.status !== job.status) {
    actions.dataset.status = job.status;
    actions.innerHTML = running
      ? `<button class="btn" data-modal-close type="button">${esc(t("Ocultar"))}</button>`
      : `<button class="btn primary" data-modal-close type="button">${esc(t("Cerrar"))}</button>`;
    if (!running) {
      const b = actions.querySelector("button");
      if (b) b.focus();
    }
  }

  if (!running) renderJobLeftovers(job);
}

/** Muestra los restos que quedaron tras desinstalar, con boton para limpiarlos. */
function renderJobLeftovers(job) {
  const modal = modalRootEl.querySelector(".modal");
  if (!modal) return;
  const existing = modal.querySelector("#job-leftovers");
  if (existing) existing.remove();
  const leftovers = job.leftovers || [];
  const msg = state.leftoversMsg;
  if (!leftovers.length && !msg) return;

  const total = leftovers.reduce((s, l) => s + (l.bytes || 0), 0);
  const block = document.createElement("div");
  block.className = "leftovers";
  block.id = "job-leftovers";
  let html = "";
  if (leftovers.length) {
    html +=
      `<div class="panel-item-meta" style="margin:0"><strong>${esc(t("Restos encontrados: {n}", { n: leftovers.length }))}</strong>&nbsp;(${esc(fmtBytes(total))})</div>` +
      `<div class="leftovers-list">` +
      leftovers
        .map(
          (l) =>
            `<div class="leftover-row"><span class="leftover-path">${esc(l.path)}</span><span class="leftover-kind">${esc(tr(l.kind))}</span><span class="leftover-size">${esc(fmtBytes(l.bytes))}</span></div>`
        )
        .join("") +
      `</div>`;
  }
  if (msg) html += `<p class="panel-item-msg">${esc(tr(msg))}</p>`;
  if (leftovers.length) {
    html += `<div class="modal-actions" style="margin-top:10px"><button class="btn" type="button" data-action="clean-job-leftovers" data-job="${esc(job.id)}">${esc(t("Mover a la papelera"))}</button></div>`;
  }
  block.innerHTML = html;
  const jobActions = modal.querySelector("#job-actions");
  if (jobActions) modal.insertBefore(block, jobActions);
  else modal.appendChild(block);
}

async function cleanJobLeftovers(jobId) {
  if (jobId && state.queue.some((q) => q.job && q.job.id === jobId)) {
    await cleanQueueLeftovers(jobId);
    return;
  }
  const job = state.activeJob;
  if (!job || !job.leftovers || !job.leftovers.length) return;
  const paths = job.leftovers.map((l) => l.path);
  try {
    const res = await tauriInvoke("clean_leftovers", { paths });
    const removed = new Set(res.removed || []);
    job.leftovers = job.leftovers.filter((l) => !removed.has(l.path));
    if (res.removed && res.removed.length) {
      state.leftoversMsg = t("Se movieron a la papelera: {n} ({size}).", { n: res.removed.length, size: fmtBytes(res.freed_bytes) });
    } else {
      state.leftoversMsg = t("No se pudo mover nada a la papelera.");
    }
    if (res.failed && res.failed.length) {
      state.leftoversMsg += " " + t("No se pudo limpiar {n} elemento(s).", { n: res.failed.length });
    }
  } catch (e) {
    state.leftoversMsg = t("No se pudieron limpiar los restos.");
  }
  if (state.activeJob && state.activeJob.id === jobId) updateProgressModal(job);
}

function appStillInstalled(job) {
  return state.apps.some((a) => a.id === job.app_id);
}

function pollJob(jobId) {
  clearTimeout(pollTimer);
  const tick = async () => {
    try {
      const job = await tauriInvoke("uninstall_status", { jobId });
      state.activeJob = job;
      // Solo actualiza si el dialogo muestra este trabajo.
      if (state.activeJob && state.activeJob.id === jobId) updateProgressModal(job);
      if (job.status === "running") {
        // El backend vigila la clave de registro de la app; aqui solo se lee
        // el estado del trabajo. No se reescanea todo el registro.
        pollTimer = setTimeout(tick, 150);
        return;
      }
      // La lista se refresca sola al terminar. Si la app ya no esta en el
      // registro, la desinstalacion fue exitosa aunque el proceso haya dado
      // un codigo raro o haya terminado antes que su ventana.
      await runScan();
      if (job.status !== "success" && !appStillInstalled(job)) {
        job.status = "success";
        job.message = t("Desinstalación completada.");
        state.activeJob = job;
        updateProgressModal(job);
      }
    } catch (e) {
      pollTimer = setTimeout(tick, 400);
    }
  };
  pollTimer = setTimeout(tick, 120);
}

/* ---------------- cola de desinstalacion ---------------- */

function statusBadge(status) {
  if (status === "success") return badge(t("Completada"), "good");
  if (status === "cancelled") return badge(t("Cancelada"), "warn");
  if (status === "incomplete") return badge(t("Incompleta"), "warn");
  if (status === "failed") return badge(t("Fallida"), "warn");
  if (status === "running") return badge(t("En curso"), "msi");
  return badge(t("Pendiente"));
}

function isModalKind(kind) {
  const modal = modalRootEl.querySelector(".modal");
  return !modalRootEl.hidden && !!modal && modal.dataset.kind === kind;
}

function isQueued(id) {
  return state.queue.some((q) => q.appId === id && (q.status === "pending" || q.status === "running"));
}

function loadQueueRestore() {
  try {
    const v = localStorage.getItem(QUEUE_RESTORE_KEY);
    if (v !== null) return v === "1";
  } catch (e) {
    /* sin preferencias guardadas */
  }
  return true;
}

function saveQueueRestore() {
  try {
    localStorage.setItem(QUEUE_RESTORE_KEY, state.queueRestore ? "1" : "0");
  } catch (e) {
    /* sin almacenamiento */
  }
}

function loadQueueKeep() {
  try {
    const v = localStorage.getItem(QUEUE_KEEP_KEY);
    if (v !== null) return v === "1";
  } catch (e) {
    /* sin preferencias guardadas */
  }
  return true;
}

function saveQueueKeep() {
  try {
    localStorage.setItem(QUEUE_KEEP_KEY, state.queueKeep ? "1" : "0");
  } catch (e) {
    /* sin almacenamiento */
  }
}

/** Guarda en el equipo las apps pendientes de la cola. */
function saveQueue() {
  try {
    if (!state.queueKeep) {
      localStorage.removeItem(QUEUE_SAVED_KEY);
      return;
    }
    const items = state.queue
      .filter((q) => q.status === "pending" || q.status === "running")
      .map((q) => ({
        appId: q.appId,
        name: q.name,
        publisher: q.publisher || "",
        plan: q.plan || {},
        silent: !!q.silent,
        restorePoint: !!q.restorePoint,
      }));
    if (items.length) localStorage.setItem(QUEUE_SAVED_KEY, JSON.stringify(items));
    else localStorage.removeItem(QUEUE_SAVED_KEY);
  } catch (e) {
    /* sin almacenamiento */
  }
}

/** Recupera la cola guardada al abrir la app. */
function loadQueue() {
  if (!state.queueKeep) return [];
  try {
    const raw = localStorage.getItem(QUEUE_SAVED_KEY);
    if (!raw) return [];
    const list = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return list
      .filter((it) => it && it.appId && it.name)
      .map((it) => ({
        appId: it.appId,
        name: it.name,
        publisher: it.publisher || "",
        plan: it.plan || {},
        silent: !!it.silent,
        restorePoint: it.restorePoint != null ? !!it.restorePoint : state.queueRestore,
        status: "pending",
        message: "",
        elapsed_ms: 0,
        leftovers: [],
        job: null,
      }));
  } catch (e) {
    return [];
  }
}

function syncQueueMarks() {
  const ids = new Set(
    state.queue.filter((q) => q.status === "pending" || q.status === "running").map((q) => q.appId)
  );
  const sig = [...ids].sort().join("|");
  const changed = state.queueMarkSig !== sig;
  state.queueMarkSig = sig;
  for (const [id, el] of rowEls) {
    const on = ids.has(id);
    el.classList.toggle("is-queued", on);
    const mark = el.querySelector(".q-mark");
    if (mark) mark.hidden = !on;
  }
  if (!changed) return;
  if (state.selectedId) {
    const app = state.apps.find((a) => a.id === state.selectedId);
    if (app) renderDetail(app);
  }
  if (isModalKind("disk")) renderDiskModal();
}

function updateQueueBadge() {
  const pending = state.queue.filter((q) => q.status === "pending" || q.status === "running").length;
  queueBadge.hidden = pending === 0;
  queueBadge.textContent = String(pending);
  syncQueueMarks();
  saveQueue();
}

async function addToQueue(app) {
  if (!tauriInvoke) return;
  if (state.queue.some((q) => q.appId === app.id && q.status === "pending")) {
    state.queueMessage = t("{name} ya estaba en la cola.", { name: app.name });
    return;
  }
  try {
    const plan = await tauriInvoke("uninstall_plan", { appId: app.id });
    if (plan.self_uninstall) {
      showModalMessage(t("Cola de desinstalación"), t("UnRUSTaller no se puede agregar a la cola: desinstálala desde su ficha, con el botón Desinstalar."));
      return;
    }
    state.queue.push({
      appId: app.id,
      name: app.name,
      publisher: app.publisher || "",
      plan,
      silent: plan.silent_available,
      restorePoint: state.queueRestore,
      status: "pending",
      message: "",
      elapsed_ms: 0,
      leftovers: [],
      job: null,
    });
    state.queueMessage = null;
    // La app va directo a la cola: la ventana solo se abre con el boton Cola.
    updateQueueBadge();
  } catch (err) {
    showModalMessage(t("No se puede desinstalar"), tr(String(err)));
  }
}

function queueItemHtml(item) {
  const chips = [];
  if (item.silent) chips.push(badge(t("Silenciosa"), "good"));
  if (item.restorePoint) chips.push(badge(t("Punto de restauración")));
  if (item.status === "running") chips.push(badge(t("En curso"), "msi"));
  const removable =
    item.status === "pending" && !state.queueRunning
      ? `<button class="icon-mini" type="button" data-action="queue-remove" data-id="${esc(item.appId)}" aria-label="${esc(t("Quitar de la cola"))}" title="${esc(t("Quitar de la cola"))}">${X_SVG}</button>`
      : "";
  let leftHtml = "";
  if (item.leftovers && item.leftovers.length && item.job) {
    const total = item.leftovers.reduce((s, l) => s + (l.bytes || 0), 0);
    leftHtml =
      `<div class="leftovers" style="margin-top:8px;padding-top:8px">` +
      `<div class="panel-item-meta" style="margin:0"><strong>${esc(t("Restos: {n}", { n: item.leftovers.length }))}</strong>&nbsp;(${esc(fmtBytes(total))})</div>` +
      `<div class="leftovers-list">` +
      item.leftovers
        .map(
          (l) =>
            `<div class="leftover-row"><span class="leftover-path">${esc(l.path)}</span><span class="leftover-size">${esc(fmtBytes(l.bytes))}</span></div>`
        )
        .join("") +
      `</div>` +
      `<div class="modal-actions" style="margin-top:8px"><button class="btn" type="button" data-action="clean-job-leftovers" data-job="${esc(item.job.id)}">${esc(t("Mover a la papelera"))}</button></div>` +
      `</div>`;
  }
  const runningMsg =
    item.status === "running"
      ? `<p class="panel-item-msg"><span data-role="queue-msg">${esc(tr(item.message) || t("En curso…"))}</span><span data-role="queue-elapsed"> · ${esc(fmtElapsed(item.elapsed_ms))}</span></p>`
      : "";
  return (
    `<div class="panel-item${item.status !== "pending" && item.status !== "running" ? " is-done" : ""}" data-queue-id="${esc(item.appId)}">` +
    `<div class="panel-item-main">` +
    `<div class="panel-item-name">${esc(item.name)}</div>` +
    `<div class="panel-item-meta">${statusBadge(item.status)}${chips.join("")}` +
    (item.status !== "running" && item.elapsed_ms ? `<span>${esc(fmtElapsed(item.elapsed_ms))}</span>` : "") +
    `</div>` +
    runningMsg +
    (item.status !== "pending" && item.status !== "running" && item.message
      ? `<p class="panel-item-msg">${esc(tr(item.message))}</p>`
      : "") +
    leftHtml +
    `</div><div class="panel-item-side">${removable}</div></div>`
  );
}

function renderQueueModal() {
  const items = state.queue;
  const running = state.queueRunning;
  const alreadyOpen = isModalKind("queue");
  modalRootEl.hidden = false;
  const rows = items.length
    ? items.map(queueItemHtml).join("")
    : `<p class="panel-empty">${esc(t("La cola está vacía. Marca aplicaciones con la casilla y pulsa «Enviar a cola», o usa el botón «Cola» en el panel de detalles."))}</p>`;
  const pending = items.some((q) => q.status === "pending");
  const done = items.some((q) => q.status !== "pending" && q.status !== "running");
  const finished = items.filter((q) => q.status !== "pending" && q.status !== "running").length;
  const pct = items.length ? Math.round((finished / items.length) * 100) : 0;
  const subText = items.length
    ? t("{n} app(s) en la cola. Se desinstalan una por una.", { n: items.length })
    : t("Sin aplicaciones en cola.");
  const progressHtml = items.length
    ? `<div class="progress queue-progress" id="queue-progress"><div class="progress-bar" style="width:${pct}%"></div></div>` +
      `<p class="chart-note" style="margin-top:6px">${esc(t("{a} de {b} terminadas.", { a: finished, b: items.length }))}</p>`
    : "";
  const msgHtml = state.queueMessage ? `<p class="panel-item-msg">${esc(state.queueMessage)}</p>` : "";

  const actions = running
    ? `<button class="btn" data-modal-close type="button">${esc(t("Ocultar"))}</button>` +
      `<button class="btn danger" type="button" data-action="queue-cancel"${state.queueCancelRequested ? " disabled" : ""}>${esc(state.queueCancelRequested ? t("Cancelando…") : t("Cancelar"))}</button>`
    : (done ? `<button class="btn" type="button" data-action="queue-clear-done">${esc(t("Quitar terminadas"))}</button>` : "") +
      `<button class="btn" data-modal-close type="button">${esc(t("Cerrar"))}</button>` +
      `<button class="btn primary" id="queue-start" type="button" ${pending ? "" : "disabled"}>${esc(t("Iniciar cola"))}</button>`;
  const actionsKey = `${running ? "1" : "0"}|${state.queueCancelRequested ? "1" : "0"}|${done ? "1" : "0"}|${pending ? "1" : "0"}`;
  const progressKey = `${finished}/${items.length}/${pct}`;
  // Firma de la lista sin el avance del trabajo en curso: mientras algo corre
  // solo cambia el texto de tiempo, que se actualiza en sitio.
  const listSig = items
    .map((q) =>
      [
        q.appId,
        q.status,
        q.silent ? "1" : "0",
        q.restorePoint ? "1" : "0",
        q.status !== "running" ? q.message || "" : "",
        q.status !== "running" ? q.elapsed_ms || 0 : "",
        (q.leftovers || []).map((l) => l.path).join("|"),
        q.job ? q.job.id : "",
      ].join("~")
    )
    .join("§");

  if (!alreadyOpen) {
    modalRootEl.innerHTML =
      `<div class="modal wide" data-kind="queue" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
      `<div class="modal-head"><div>` +
      `<h2 class="modal-title" id="modal-title">${esc(t("Cola de desinstalación"))}</h2>` +
      `<p class="modal-sub">${esc(subText)}</p>` +
      `</div><button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button></div>` +
      `<label class="modal-check"><input type="checkbox" id="queue-restore"${state.queueRestore ? " checked" : ""}${running ? " disabled" : ""}>` +
      `<span>${esc(t("Crear un punto de restauración antes de cada app"))}<small>${esc(t("Opcional. Requiere administrador."))}</small></span></label>` +
      `<div id="queue-progress-slot" data-key="${esc(progressKey)}">${progressHtml}</div>` +
      `<div class="panel-list" id="queue-list" data-sig="${esc(listSig)}">${rows}</div>` +
      `<div id="queue-msg-slot">${msgHtml}</div>` +
      `<div class="modal-actions" id="queue-actions" data-key="${esc(actionsKey)}">${actions}</div>` +
      `</div>`;
  } else {
    // Se actualiza solo lo que cambia: la lista no se reconstruye mientras
    // solo avanza el tiempo del trabajo en curso, y los botones no se tocan
    // si su estado es el mismo (asi el clic y el hover no parpadean).
    const root = modalRootEl.querySelector(".modal");
    const sub = root.querySelector(".modal-sub");
    if (sub && sub.textContent !== subText) sub.textContent = subText;
    const restoreEl = root.querySelector("#queue-restore");
    if (restoreEl) {
      const shouldCheck = !!state.queueRestore;
      if (restoreEl.checked !== shouldCheck) restoreEl.checked = shouldCheck;
      if (restoreEl.disabled !== running) restoreEl.disabled = running;
    }
    const slot = root.querySelector("#queue-progress-slot");
    if (slot && slot.dataset.key !== progressKey) {
      slot.innerHTML = progressHtml;
      slot.dataset.key = progressKey;
    }
    const msgSlot = root.querySelector("#queue-msg-slot");
    if (msgSlot && msgSlot.innerHTML !== msgHtml) msgSlot.innerHTML = msgHtml;
    const actEl = root.querySelector("#queue-actions");
    if (actEl && actEl.dataset.key !== actionsKey) {
      actEl.innerHTML = actions;
      actEl.dataset.key = actionsKey;
    }
    const list = root.querySelector("#queue-list");
    if (list) {
      if (list.dataset.sig !== listSig) {
        const top = list.scrollTop;
        list.innerHTML = rows;
        list.scrollTop = top;
        list.dataset.sig = listSig;
      } else {
        for (const q of items) {
          if (q.status !== "running") continue;
          const row = [...list.children].find((el) => el.dataset.queueId === q.appId);
          if (!row) continue;
          const msgEl = row.querySelector('[data-role="queue-msg"]');
          const elapsedEl = row.querySelector('[data-role="queue-elapsed"]');
          const msg = tr(q.message) || t("En curso…");
          if (msgEl && msgEl.textContent !== msg) msgEl.textContent = msg;
          const elapsed = ` · ${fmtElapsed(q.elapsed_ms)}`;
          if (elapsedEl && elapsedEl.textContent !== elapsed) elapsedEl.textContent = elapsed;
        }
      }
    }
  }

  if (!running) {
    const b = modalRootEl.querySelector("#queue-start");
    if (b && !b.disabled && document.activeElement !== b) b.focus();
  }
}

/** Cancela la desinstalacion en curso y detiene la cola. */
async function cancelQueueRun() {
  if (!state.queueRunning || state.queueCancelRequested) return;
  state.queueCancelRequested = true;
  state.queueMessage = t("Cancelando la desinstalación en curso…");
  if (isModalKind("queue")) renderQueueModal();
  const item = state.queue.find((q) => q.status === "running" && q.job);
  if (item && item.job && tauriInvoke) {
    try {
      await tauriInvoke("cancel_uninstall", { jobId: item.job.id });
    } catch (e) {
      /* el trabajo ya terminó */
    }
  }
}

async function processQueue() {
  if (state.queueRunning) return;
  const pending = state.queue.filter((q) => q.status === "pending");
  if (!pending.length) return;
  state.queueRunning = true;
  state.queueCancelRequested = false;
  state.queueMessage = null;
  let anySuccess = false;
  let anyFinished = false;
  let lastFailure = null;

  for (const item of pending) {
    item.restorePoint = state.queueRestore;
  }
  if (isModalKind("queue")) renderQueueModal();

  for (const item of pending) {
    if (state.queueCancelRequested) break;
    if (item.status !== "pending") continue;
    item.status = "running";
    item.message = item.restorePoint ? t("Preparando…") : t("Iniciando el desinstalador…");
    item.elapsed_ms = 0;
    item.job = null;
    if (isModalKind("queue")) renderQueueModal();
    try {
      const job = await tauriInvoke("start_uninstall", {
        appId: item.appId,
        silent: item.silent,
        restorePoint: item.restorePoint,
      });
      item.job = job;
      if (state.queueCancelRequested) {
        try {
          await tauriInvoke("cancel_uninstall", { jobId: job.id });
        } catch (e) {
          /* el trabajo ya terminó */
        }
      }
      for (;;) {
        const j = await tauriInvoke("uninstall_status", { jobId: job.id });
        item.status = j.status;
        item.message = j.message;
        item.elapsed_ms = j.elapsed_ms;
        item.leftovers = j.leftovers || [];
        item.job = j;
        if (j.status !== "running") break;
        // El backend vigila solo la clave de registro de la app; no se
        // reescanea todo el registro mientras la cola trabaja.
        if (isModalKind("queue")) renderQueueModal();
        await sleep(150);
      }
      if (item.status === "success") {
        anySuccess = true;
      } else {
        lastFailure = `${item.name}: ${item.message}`;
      }
      anyFinished = true;
    } catch (err) {
      item.status = "failed";
      item.message = String(err);
      lastFailure = `${item.name}: ${String(err)}`;
    }
    if (item.status === "running") item.status = "failed";
    updateQueueBadge();
    if (isModalKind("queue")) renderQueueModal();
  }

  const stopped = state.queueCancelRequested;
  state.queueRunning = false;
  state.queueCancelRequested = false;
  updateQueueBadge();
  if (anyFinished) await runScan();
  for (const item of pending) {
    if (item.job && item.status !== "success" && !appStillInstalled(item.job)) {
      item.status = "success";
      item.message = t("Desinstalación completada.");
    }
  }
  if (stopped && state.queue.some((q) => q.status === "pending")) {
    state.queueMessage = t("Cola detenida. Las aplicaciones pendientes siguen en la cola.");
  }
  if (isModalKind("queue")) renderQueueModal();
}

async function cleanQueueLeftovers(jobId) {
  const item = state.queue.find((q) => q.job && q.job.id === jobId);
  if (!item || !item.leftovers || !item.leftovers.length) return;
  const paths = item.leftovers.map((l) => l.path);
  try {
    const res = await tauriInvoke("clean_leftovers", { paths });
    const removed = new Set(res.removed || []);
    item.leftovers = item.leftovers.filter((l) => !removed.has(l.path));
    if (res.removed && res.removed.length) {
      state.queueMessage = t("{name}: se movieron a la papelera {n} elemento(s) ({size}).", { name: item.name, n: res.removed.length, size: fmtBytes(res.freed_bytes) });
    } else {
      state.queueMessage = t("{name}: no se pudo mover nada a la papelera.", { name: item.name });
    }
    if (res.failed && res.failed.length) {
      state.queueMessage += " " + t("No se pudo limpiar {n} elemento(s).", { n: res.failed.length });
    }
  } catch (e) {
    state.queueMessage = t("{name}: no se pudieron limpiar los restos.", { name: item.name });
  }
  if (isModalKind("queue")) renderQueueModal();
}

/* ---------------- historial ---------------- */

async function openHistory() {
  if (!tauriInvoke) return;
  try {
    state.history = await tauriInvoke("uninstall_history");
  } catch (e) {
    state.history = [];
  }
  renderHistoryModal();
}

function historyItemHtml(h) {
  const chips = [];
  if (h.exit_code != null) chips.push(`<span>${esc(t("código {n}", { n: h.exit_code }))}</span>`);
  if (h.silent) chips.push(badge(t("Silenciosa"), "good"));
  if (h.elevated) chips.push(badge(t("Administrador"), "warn"));
  if (h.restore_point) {
    const ok = h.restore_note && h.restore_note.indexOf("Punto de restauración creado") === 0;
    chips.push(badge(ok ? t("Punto de restauración") : t("Punto de restauración falló"), ok ? "good" : "warn"));
  }
  if (h.leftovers_bytes) chips.push(`<span>${esc(t("restos: {v}", { v: fmtBytes(h.leftovers_bytes) }))}</span>`);
  return (
    `<div class="panel-item"><div class="panel-item-main">` +
    `<div class="panel-item-name">${esc(h.app_name)}</div>` +
    `<div class="panel-item-meta">${statusBadge(h.status)}` +
    `<span>${esc(fmtDateTime(h.started_unix_ms))}</span><span>${esc(fmtElapsed(h.elapsed_ms))}</span>${chips.join("")}` +
    `</div>` +
    (h.message ? `<p class="panel-item-msg">${esc(tr(h.message))}</p>` : "") +
    `</div></div>`
  );
}

function renderHistoryModal() {
  const list = state.history || [];
  modalRootEl.hidden = false;
  const rows = list.length
    ? list.map(historyItemHtml).join("")
    : `<p class="panel-empty">${esc(t("Todavía no desinstalaste nada desde la app."))}</p>`;
  modalRootEl.innerHTML =
    `<div class="modal wide" data-kind="history" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head"><div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Historial de desinstalaciones"))}</h2>` +
    `<p class="modal-sub">${list.length ? esc(t("{n} registro(s), del más reciente al más viejo.", { n: list.length })) : esc(t("Sin registros."))}</p>` +
    `</div><button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button></div>` +
    `<div class="panel-list" id="history-list">${rows}</div>` +
    `<div class="modal-actions">` +
    (list.length ? `<button class="btn" type="button" data-action="history-clear">${esc(t("Vaciar historial"))}</button>` : "") +
    `<button class="btn primary" data-modal-close type="button">${esc(t("Cerrar"))}</button></div></div>`;
}

async function clearHistory() {
  try {
    await tauriInvoke("clear_history");
    state.history = [];
  } catch (e) {
    /* nada */
  }
  renderHistoryModal();
}

/* ---------------- uso de disco por app ---------------- */

function openDiskModal() {
  if (!isModalKind("disk")) modalRootEl.hidden = false;
  renderDiskModal();
}

function renderDiskModal() {
  const items = state.apps
    .map((a) => ({ a, b: sizeBytes(a), real: state.sizes.has(a.id) }))
    .filter((x) => x.b != null && x.b > 0)
    .sort((x, y) => y.b - x.b);
  const total = items.reduce((s, x) => s + x.b, 0);
  const top = items.slice(0, 15);
  const max = top.length ? top[0].b : 1;
  const measured = state.apps.reduce((n, a) => n + (state.sizes.has(a.id) ? 1 : 0), 0);

  // Si la app elegida ya no esta en la lista visible, se cierra el panel.
  if (state.diskSelectedId && !top.some((x) => x.a.id === state.diskSelectedId)) {
    state.diskSelectedId = null;
  }
  const selected = state.diskSelectedId ? state.apps.find((a) => a.id === state.diskSelectedId) : null;

  const rows = top
    .map((x) => {
      const pct = Math.max(2, Math.min(100, (x.b / max) * 100));
      const active = x.a.id === state.diskSelectedId;
      const queued = isQueued(x.a.id);
      return (
        `<button class="chart-row${active ? " is-active" : ""}${queued ? " is-queued" : ""}" type="button" data-disk-app="${esc(x.a.id)}" title="${esc(x.a.name)} — ${esc(fmtBytes(x.b))}" aria-pressed="${active}">` +
        `<span class="chart-name"><span class="chart-name-text">${esc(x.a.name)}</span>${queued ? `<span class="q-mark">${esc(t("En cola"))}</span>` : ""}</span>` +
        `<div class="chart-track"><div class="chart-fill${x.real ? "" : " est"}" style="width:${pct.toFixed(1)}%"></div></div>` +
        `<span class="chart-val">${x.real ? "" : "~"}${esc(fmtBytes(x.b))}</span>` +
        `</button>`
      );
    })
    .join("");

  const detailHtml = selected
    ? detailInnerHtml(selected)
    : `<div class="disk-detail-empty">${esc(t("Selecciona una app de la lista."))}</div>`;
  const wasOpen = isModalKind("disk") && !!modalRootEl.querySelector("#disk-detail.is-open");

  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal wide disk-modal" data-kind="disk" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head"><div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Uso de disco por aplicación"))}</h2>` +
    `<p class="modal-sub">${esc(t("Las {n} apps más grandes de {total}.", { n: top.length, total: state.apps.length }))}</p>` +
    `</div><button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button></div>` +
    `<div class="disk-total"><strong>${esc(fmtBytes(total))}</strong><span>${esc(t("en {n} apps con tamaño conocido", { n: items.length }))}</span></div>` +
    `<div class="disk-layout">` +
    `<div class="disk-main">` +
    (top.length ? `<div class="chart">${rows}</div>` : `<p class="panel-empty">${esc(t("Todavía no hay tamaños disponibles."))}</p>`) +
    `<p class="chart-note">${esc(t("Las barras claras usan el tamaño real medido en disco. Las tenues, con «~», usan el tamaño declarado por la app. Medidos: {a} de {b}.", { a: measured, b: state.apps.length }))}</p>` +
    `<p class="chart-note">${esc(t("Haz clic en una app para ver sus datos, desinstalarla, enviarla a la cola o abrir su carpeta."))}</p>` +
    `</div>` +
    `<aside class="disk-detail" id="disk-detail" aria-live="polite"><div class="disk-detail-inner">${detailHtml}</div></aside>` +
    `</div>` +
    `<div class="modal-actions"><button class="btn primary" data-modal-close type="button">${esc(t("Cerrar"))}</button></div></div>`;

  const detailPanel = modalRootEl.querySelector("#disk-detail");
  if (selected && detailPanel) {
    // El panel se despliega en el siguiente cuadro para que se vea la animacion;
    // si ya estaba abierto (por ejemplo al actualizar tamanos) no se repite.
    if (wasOpen) detailPanel.classList.add("is-open");
    else requestAnimationFrame(() => detailPanel.classList.add("is-open"));
    const iconEl = detailPanel.querySelector("[data-icon-id]");
    if (iconEl) registerIconTarget(selected.id, iconEl);
    attachTilt(detailPanel);
  }
}

/* ---------------- apariencia ---------------- */

const QUEUE_RESTORE_KEY = "unrustaller.queue.restore.v1";
const QUEUE_KEEP_KEY = "unrustaller.queue.keep.v1";
const QUEUE_SAVED_KEY = "unrustaller.queue.saved.v1";
const APPEARANCE_KEY = "unrustaller.appearance.v1";
const DEFAULT_APPEARANCE = { theme: "system", material: "acrylic", intensity: 60, panel: 34, accent: "#5cc8ff", bg: "auto" };
const ACCENT_SWATCHES = ["#5cc8ff", "#8b93ff", "#3ddc97", "#fbbf6b", "#ff6b6b", "#e879f9", "#22d3ee", "#a3e635"];
const BG_SWATCHES = ["#0d0f17", "#111827", "#1b1426", "#0f1f1c", "#241419", "#eef2f8", "#f8fafc", "#e9eef6"];
const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
let nativeEffectKey = "";

function hexToRgb(hex) {
  let h = String(hex || "").replace("#", "").trim();
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  if (h.length !== 6 || /[^0-9a-f]/i.test(h)) return { r: 13, g: 15, b: 23 };
  return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16) };
}

function rgbHex(r, g, b) {
  return (
    "#" +
    [r, g, b]
      .map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0"))
      .join("")
  );
}

function mixRgb(a, b, t) {
  return { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t };
}

function resolveTheme(a) {
  if (a.theme === "dark") return "dark";
  if (a.theme === "light") return "light";
  return systemDark.matches ? "dark" : "light";
}

function loadAppearance() {
  try {
    const raw = localStorage.getItem(APPEARANCE_KEY);
    if (raw) return { ...DEFAULT_APPEARANCE, ...JSON.parse(raw) };
  } catch (e) {
    /* sin preferencias guardadas */
  }
  return { ...DEFAULT_APPEARANCE };
}

function saveAppearance() {
  try {
    localStorage.setItem(APPEARANCE_KEY, JSON.stringify(state.appearance));
  } catch (e) {
    /* sin almacenamiento */
  }
}

function applyAppearance() {
  const a = state.appearance;
  if (!a) return;
  const root = document.documentElement;
  const theme = resolveTheme(a);
  const dark = theme === "dark";
  if (root.dataset.theme !== theme) root.dataset.theme = theme;
  root.style.colorScheme = theme;

  // Color de acento y sus derivados
  const ac = hexToRgb(a.accent);
  const strong = dark ? mixRgb(ac, { r: 255, g: 255, b: 255 }, 0.12) : mixRgb(ac, { r: 0, g: 0, b: 0 }, 0.18);
  root.style.setProperty("--accent", a.accent);
  root.style.setProperty("--accent-strong", rgbHex(strong.r, strong.g, strong.b));
  root.style.setProperty("--accent-rgb", `${ac.r}, ${ac.g}, ${ac.b}`);

  // Color de fondo: automatico segun el tema o el elegido
  const autoBg = dark ? "#0d0f17" : "#eef2f8";
  const bg = hexToRgb(a.bg && a.bg !== "auto" ? a.bg : autoBg);
  root.style.setProperty("--bg-r", String(bg.r));
  root.style.setProperty("--bg-g", String(bg.g));
  root.style.setProperty("--bg-b", String(bg.b));

  // Intensidad del fondo segun el estilo
  const i = Math.max(0, Math.min(100, Number(a.intensity))) / 100;
  let alpha;
  // Acrilico deja ver mas el escritorio (poco tinte); difuso es mas velado
  // (mas tinte), asi se distinguen aunque compartan el mismo desenfoque nativo.
  if (a.material === "solid") alpha = 1;
  else if (a.material === "mica") alpha = 0.08 + i * 0.82;
  else if (a.material === "acrylic") alpha = 0.02 + i * 0.42;
  else if (a.material === "blur") alpha = 0.34 + i * 0.6;
  else alpha = 0.06 + i * 0.74;
  root.style.setProperty("--bg-a", alpha.toFixed(3));

  // Paneles: en oscuro se derivan del color de fondo; en claro mandan las variables del tema
  if (dark) {
    const p = mixRgb(bg, { r: 0, g: 0, b: 0 }, 0.45);
    root.style.setProperty("--panel-r", String(Math.round(p.r)));
    root.style.setProperty("--panel-g", String(Math.round(p.g)));
    root.style.setProperty("--panel-b", String(Math.round(p.b)));
  } else {
    root.style.removeProperty("--panel-r");
    root.style.removeProperty("--panel-g");
    root.style.removeProperty("--panel-b");
  }
  const pa = 0.06 + (Math.max(0, Math.min(100, Number(a.panel))) / 100) * 0.84;
  root.style.setProperty("--panel-a", pa.toFixed(3));

  // Efecto nativo de la ventana (solo cuando cambia el estilo o el tema)
  const key = `${a.material}|${theme}`;
  if (tauriInvoke) {
    if (key !== nativeEffectKey) {
      nativeEffectKey = key;
      tauriInvoke("set_window_effect", { mode: a.material, dark })
        .then((env) => {
          appEl.classList.toggle("no-mica", a.material !== "solid" && !(env && (env.mica || env.acrylic)));
          appEl.classList.toggle("acrylic", !!(env && env.acrylic));
        })
        .catch(() => {
          nativeEffectKey = "";
        });
    }
  } else {
    appEl.classList.toggle("no-mica", a.material !== "solid");
  }
}

function initAppearance() {
  state.appearance = loadAppearance();
  applyAppearance();
  if (systemDark.addEventListener) {
    systemDark.addEventListener("change", () => {
      if (state.appearance && state.appearance.theme === "system") applyAppearance();
    });
  }
}

function setAppearance(patch) {
  state.appearance = { ...state.appearance, ...patch };
  saveAppearance();
  applyAppearance();
}

function renderSettingsModal() {
  const a = state.appearance || DEFAULT_APPEARANCE;
  const dark = resolveTheme(a) === "dark";
  const autoBg = dark ? "#0d0f17" : "#eef2f8";
  const bgValue = a.bg && a.bg !== "auto" ? a.bg : autoBg;
  const themes = [
    ["light", t("Claro")],
    ["dark", t("Oscuro")],
    ["system", t("Sistema")],
  ];
  const materials = [
    ["acrylic", t("Acrílico"), t("Desenfoque intenso, poco tinte"), "pv-acrylic"],
    ["mica", t("Mica"), t("Fondo del escritorio"), "pv-mica"],
    ["blur", t("Difuso"), t("Desenfoque suave, más velado"), "pv-blur"],
    ["solid", t("Sólido"), t("Sin transparencia"), "pv-solid"],
  ];
  modalRootEl.hidden = false;
  modalRootEl.innerHTML =
    `<div class="modal wide" data-kind="settings" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head"><div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Apariencia"))}</h2>` +
    `<p class="modal-sub">${esc(t("Tema, fondo, acento e intensidades. Se aplica al instante y se guarda."))}</p>` +
    `</div><button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Tema"))}</div><div class="segmented" role="group" aria-label="${esc(t("Tema"))}">` +
    themes
      .map(
        ([v, label]) =>
          `<button class="seg${a.theme === v ? " is-active" : ""}" type="button" data-action="set-theme" data-value="${v}" aria-pressed="${a.theme === v}">${esc(label)}</button>`
      )
      .join("") +
    `</div></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Idioma"))}</div><div class="segmented" role="group" aria-label="${esc(t("Idioma"))}">` +
    `<button class="seg${lang === "es" ? " is-active" : ""}" type="button" data-action="set-lang" data-value="es" aria-pressed="${lang === "es"}">Español</button>` +
    `<button class="seg${lang === "en" ? " is-active" : ""}" type="button" data-action="set-lang" data-value="en" aria-pressed="${lang === "en"}">English</button>` +
    `</div><p class="panel-item-msg" style="margin:8px 0 0">${esc(t("Se recarga la interfaz al cambiar el idioma."))}</p></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Estilo de fondo"))}</div><div class="settings-tiles">` +
    materials
      .map(
        ([v, label, hint, pv]) =>
          `<button class="tile${a.material === v ? " is-active" : ""}" type="button" data-action="set-material" data-value="${v}" aria-pressed="${a.material === v}"><span class="tile-preview ${pv}"></span>${esc(label)}<small>${esc(hint)}</small></button>`
      )
      .join("") +
    `</div></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Color de acento"))} <span id="set-accent-val">${esc(a.accent)}</span></div><div class="swatches">` +
    ACCENT_SWATCHES.map(
      (c) =>
        `<button class="swatch${String(a.accent).toLowerCase() === c ? " is-active" : ""}" type="button" style="background:${c}" data-action="set-accent" data-value="${c}" aria-label="${esc(t("Acento {c}", { c }))}"></button>`
    ).join("") +
    `<label class="color-field"><input class="color-input" type="color" id="set-accent" value="${esc(a.accent)}" aria-label="${esc(t("Color de acento personalizado"))}"></label>` +
    `</div></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Color de fondo"))} <span id="set-bg-val">${esc(a.bg === "auto" ? t("Automático") : a.bg)}</span></div><div class="swatches">` +
    BG_SWATCHES.map(
      (c) =>
        `<button class="swatch${String(a.bg).toLowerCase() === c ? " is-active" : ""}" type="button" style="background:${c}" data-action="set-bg" data-value="${c}" aria-label="${esc(t("Fondo {c}", { c }))}"></button>`
    ).join("") +
    `<label class="color-field"><input class="color-input" type="color" id="set-bg" value="${esc(bgValue)}" aria-label="${esc(t("Color de fondo personalizado"))}"><button class="link-btn" type="button" data-action="set-bg" data-value="auto"${a.bg === "auto" ? " disabled" : ""}>${esc(t("Automático"))}</button></label>` +
    `</div></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Intensidad del fondo"))} <span id="set-intensity-val">${Number(a.intensity)}%</span></div>` +
    `<input class="range" type="range" id="set-intensity" min="0" max="100" step="1" value="${Number(a.intensity)}" aria-label="${esc(t("Intensidad del fondo"))}"></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Opacidad de los paneles"))} <span id="set-panel-val">${Number(a.panel)}%</span></div>` +
    `<input class="range" type="range" id="set-panel" min="0" max="100" step="1" value="${Number(a.panel)}" aria-label="${esc(t("Opacidad de los paneles"))}"></div>` +
    `<div class="settings-preview">${esc(t("Vista previa: así se ven las tarjetas y los textos con este estilo."))}</div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Cola de desinstalación"))}</div>` +
    `<label class="modal-check" style="margin-top:0"><input type="checkbox" id="set-queue-restore"${state.queueRestore ? " checked" : ""}>` +
    `<span>${esc(t("Marcar por defecto «Crear un punto de restauración antes de cada app»"))}<small>${esc(t("Se aplica al agregar aplicaciones a la cola."))}</small></span></label>` +
    `<label class="modal-check"><input type="checkbox" id="set-queue-keep"${state.queueKeep ? " checked" : ""}>` +
    `<span>${esc(t("Mantener la cola al cerrar la app"))}<small>${esc(t("Las aplicaciones pendientes se recuperan al abrirla de nuevo."))}</small></span></label></div>` +
    `<div class="settings-group"><div class="settings-label">${esc(t("Actualizaciones"))} <span>v${esc(state.version || "")}</span></div>` +
    `<p class="panel-item-msg" style="margin:0 0 8px">${esc(t("Busca si hay una versión nueva publicada en GitHub."))}</p>` +
    `<button class="btn" type="button" data-action="check-update">${esc(t("Buscar actualización"))}</button></div>` +
    `<div class="modal-actions"><button class="btn" type="button" data-action="appearance-reset">${esc(t("Restablecer"))}</button><button class="btn primary" data-modal-close type="button">${esc(t("Listo"))}</button></div></div>`;
}

/* ---------------- actualizaciones (GitHub) ---------------- */

async function checkForUpdate(manual) {
  if (!tauriInvoke) return;
  if (manual) showModalMessage(t("Buscando actualización"), t("Consultando la última versión publicada en GitHub…"));
  try {
    const info = await tauriInvoke("check_update");
    state.update = info;
    if (tbUpdateEl) {
      tbUpdateEl.hidden = !info.has_update;
      tbUpdateEl.disabled = false;
      if (info.has_update) {
        tbUpdateEl.textContent = t("Actualizar a v{v}", { v: info.latest });
        tbUpdateEl.title = t("Descargar e instalar la versión v{v}", { v: info.latest });
      }
    }
    if (manual) {
      if (info.has_update) renderUpdateModal();
      else showModalMessage(t("Sin actualizaciones"), t("Ya tienes la última versión (v{v}).", { v: info.current }));
    }
  } catch (e) {
    if (manual) showModalMessage(t("No se pudo comprobar"), tr(String(e)));
  }
}

function renderUpdateModal() {
  const info = state.update;
  if (!info) return;
  modalRootEl.hidden = false;
  const notes = String(info.notes || "").trim();
  modalRootEl.innerHTML =
    `<div class="modal" data-kind="update" role="dialog" aria-modal="true" aria-labelledby="modal-title">` +
    `<div class="modal-head"><div>` +
    `<h2 class="modal-title" id="modal-title">${esc(t("Actualización disponible"))}</h2>` +
    `<p class="modal-sub">${esc(t("Tienes v{cur} y la última publicada es v{last}.", { cur: info.current, last: info.latest }))}</p>` +
    `</div><button class="modal-x" data-modal-close type="button" aria-label="${esc(t("Cerrar"))}">${X_SVG}</button></div>` +
    (notes ? `<pre class="update-notes">${esc(notes)}</pre>` : "") +
    (info.asset_url
      ? ""
      : `<p class="panel-item-msg">${esc(t("La versión nueva todavía no tiene instalador publicado."))}</p>`) +
    `<p class="panel-item-msg" id="update-status" hidden></p>` +
    `<div class="modal-actions">` +
    `<button class="btn" type="button" data-action="open-release">${esc(t("Ver en GitHub"))}</button>` +
    `<button class="btn" data-modal-close type="button">${esc(t("Más tarde"))}</button>` +
    `<button class="btn primary" id="update-install" type="button"${info.asset_url ? "" : " disabled"}>${esc(t("Descargar e instalar"))}</button>` +
    `</div></div>`;
}

async function startUpdate() {
  if (!tauriInvoke) return;
  const btn = modalRootEl.querySelector("#update-install");
  const status = modalRootEl.querySelector("#update-status");
  if (btn) btn.disabled = true;
  if (tbUpdateEl && state.update && state.update.has_update) {
    tbUpdateEl.disabled = true;
    tbUpdateEl.textContent = t("Descargando…");
  }
  if (status) {
    status.hidden = false;
    status.textContent = t("Descargando la actualización… Al terminar, la app se cerrará y se instalará la versión nueva.");
  }
  try {
    await tauriInvoke("install_update");
  } catch (e) {
    if (btn) btn.disabled = false;
    if (tbUpdateEl && state.update && state.update.has_update) {
      tbUpdateEl.disabled = false;
      tbUpdateEl.textContent = t("Actualizar a v{v}", { v: state.update.latest });
    }
    if (status) {
      status.hidden = false;
      status.textContent = t("No se pudo actualizar: {err}", { err: tr(String(e)) });
    } else {
      showModalMessage(t("No se pudo actualizar"), tr(String(e)));
    }
  }
}

/* ---------------- datos en segundo plano ---------------- */

let bgToken = 0;
let sizesChipTimer = 0;

function refreshSizesChip() {
  if (sizesChipTimer) return;
  sizesChipTimer = setTimeout(() => {
    sizesChipTimer = 0;
    const total = state.apps.length;
    const measured = state.apps.reduce((n, a) => n + (state.sizes.has(a.id) ? 1 : 0), 0);
    if (state.sizesStatus === "done") {
      chipSizes.hidden = false;
      chip(chipSizes, t("Real: {n} apps", { n: measured }), measured > 0);
    } else if (state.sizesStatus === "running") {
      chipSizes.hidden = false;
      chip(chipSizes, t("Midiendo: {a}/{b}", { a: measured, b: total }));
    } else {
      chipSizes.hidden = true;
    }
  }, 60);
}

/** Aplica tamanos medidos: actualiza la lista, el detalle y los paneles abiertos. */
function applySizes(entries) {
  let changed = false;
  let selChanged = false;
  for (const e of entries || []) {
    if (e.bytes == null) continue;
    if (state.sizes.get(e.id) === e.bytes) continue;
    state.sizes.set(e.id, e.bytes);
    changed = true;
    if (e.id === state.selectedId) selChanged = true;
  }
  if (!changed) return;
  renderList(false);
  if (selChanged) {
    const app = state.apps.find((a) => a.id === state.selectedId);
    if (app) renderDetail(app);
  }
  refreshSizesChip();
  if (isModalKind("disk")) renderDiskModal();
}

/** Lanza en segundo plano la fecha de ultimo uso y la medicion de tamanos. */
async function startBackgroundData() {
  if (!tauriInvoke) return;
  const token = ++bgToken;

  // 1. Ultimo uso (UserAssist): es rapido y no toca el disco.
  tauriInvoke("compute_last_used")
    .then((res) => {
      if (token !== bgToken) return;
      state.lastUsed = new Map((res || []).map((r) => [r.id, r.last_used_ms]));
      renderList(false);
      if (state.selectedId) {
        const app = state.apps.find((a) => a.id === state.selectedId);
        if (app) renderDetail(app);
      }
    })
    .catch(() => {});

  // 2. Tamanos: primero lo guardado, despues medir por lotes.
  try {
    const cached = await tauriInvoke("read_sizes");
    if (token !== bgToken) return;
    applySizes(cached || []);
  } catch (e) {
    /* sin cache de tamanos: se mide igual */
  }
  state.sizesStatus = "running";
  refreshSizesChip();

  const ids = state.apps.map((a) => a.id);
  const CHUNK = 16;
  for (let i = 0; i < ids.length; i += CHUNK) {
    if (token !== bgToken) return;
    try {
      const res = await tauriInvoke("compute_sizes", { ids: ids.slice(i, i + CHUNK) });
      if (token !== bgToken) return;
      applySizes(res || []);
    } catch (e) {
      /* si falla un lote se sigue con el siguiente */
    }
    refreshSizesChip();
    await sleep(0);
  }
  if (token !== bgToken) return;
  state.sizesStatus = "done";
  refreshSizesChip();
  if (state.selectedId) {
    const app = state.apps.find((a) => a.id === state.selectedId);
    if (app) renderDetail(app);
  }
  if (isModalKind("disk")) renderDiskModal();
}

/* ---------------- carga de datos ---------------- */

function populatePublishers() {
  const counts = new Map();
  for (const a of state.apps) {
    const p = a.publisher || "";
    if (!p) continue;
    counts.set(p, (counts.get(p) || 0) + 1);
  }
  const list = [...counts.entries()].sort((a, b) => b[1] - a[1] || collator.compare(a[0], b[0]));
  if (state.filters.publisher && !counts.has(state.filters.publisher)) state.filters.publisher = "";
  fPublisher.innerHTML =
    `<option value="">${esc(t("Todos los editores"))}</option>` +
    list.map(([p, n]) => `<option value="${esc(p)}">${esc(p)} (${n})</option>`).join("");
  fPublisher.value = state.filters.publisher;
}

function showApps(apps) {
  state.apps = apps;
  if (state.checked.size) {
    const ids = new Set(apps.map((a) => a.id));
    for (const id of [...state.checked]) if (!ids.has(id)) state.checked.delete(id);
  }
  populatePublishers();
  // Conserva la posicion de la lista al refrescar datos.
  renderList(false);
  if (state.selectedId) {
    const still = apps.find((a) => a.id === state.selectedId);
    if (still) renderDetail(still);
  }
}

async function runScan() {
  refreshEl.disabled = true;
  refreshEl.classList.add("is-busy");
  try {
    const res = await tauriInvoke("scan_registry");
    state.scanMs = res.scan_ms;
    // El registro pudo cambiar: los iconos se vuelven a extraer.
    iconCache.clear();
    iconPending.clear();
    iconQueue.clear();
    showApps(res.entries);
    // Quita de la cola recuperada las apps que ya no estan instaladas.
    const installed = new Set(res.entries.map((a) => a.id));
    const before = state.queue.length;
    state.queue = state.queue.filter((q) => q.status !== "pending" || installed.has(q.appId));
    if (state.queue.length !== before) {
      updateQueueBadge();
      if (isModalKind("queue")) renderQueueModal();
    }
    chip(chipScan, t("Registro: {v}", { v: fmtMs(res.scan_ms) }), res.scan_ms < 120);
  } catch (e) {
    chip(chipScan, t("Registro: error"));
  } finally {
    refreshEl.disabled = false;
    refreshEl.classList.remove("is-busy");
  }
  // Datos pesados (ultimo uso y tamano real) siempre fuera de la carga inicial.
  startBackgroundData();
}

async function boot() {
  if (!hasTauri) {
    detailEl.innerHTML = emptyDetailHtml();
    return;
  }

  // Version real de la app (la misma que llevan los instaladores).
  try {
    const v = await tauriInvoke("app_version");
    if (v && appVersionEl) {
      state.version = v;
      appVersionEl.textContent = `v${v}`;
      appVersionEl.title = `UnRUSTaller ${v}`;
    }
  } catch (e) {}

  // Busca una version nueva publicada en GitHub, sin frenar la carga.
  checkForUpdate(false);

  // 1. Primero la cache: la lista debe aparecer casi al instante.
  try {
    const cache = await tauriInvoke("read_cache");
    if (cache && cache.entries.length) {
      showApps(cache.entries);
      state.firstPaintMs = performance.now() - t0;
      chip(chipCache, t("Caché: {v}", { v: fmtMs(state.firstPaintMs) }), state.firstPaintMs < 50);
      chip(chipVisible, t("Visible en {v}", { v: fmtMs(state.firstPaintMs) }), state.firstPaintMs < 100);
    }
  } catch (e) {
    // Sin cache: seguimos con el escaneo en vivo.
  }

  // 2. Luego el registro en vivo, sin bloquear la lista ya visible.
  await runScan();
}

/* ---------------- eventos ---------------- */

listEl.addEventListener("scroll", () => {
  if (scrollRaf) return;
  scrollRaf = requestAnimationFrame(() => {
    scrollRaf = 0;
    renderWindow(false);
  });
});

if (typeof ResizeObserver !== "undefined") {
  new ResizeObserver(() => renderWindow(false)).observe(listEl);
}

listEl.addEventListener("click", (e) => {
  if (e.target.closest(".row-check")) return;
  const row = e.target.closest(".item");
  if (row) selectApp(row.dataset.id);
});

listEl.addEventListener("change", (e) => {
  const cb = e.target.closest(".row-check");
  if (!cb) return;
  setChecked(cb.dataset.check, cb.checked);
});

checkAll.addEventListener("change", () => {
  setCheckedMany(
    state.filtered.map((a) => a.id),
    checkAll.checked
  );
});

queueSelectedBtn.addEventListener("click", sendCheckedToQueue);

btnSettings.addEventListener("click", renderSettingsModal);

tbUpdateEl.addEventListener("click", () => {
  if (!state.update || !state.update.has_update) return;
  // Sin instalador publicado solo se puede ver la nota de la version.
  if (!state.update.asset_url) {
    renderUpdateModal();
    return;
  }
  startUpdate();
});

document.addEventListener("contextmenu", (e) => {
  const t = e.target;
  if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement) {
    hideCtxMenu();
    return;
  }
  e.preventDefault();
  hideCtxMenu();
  const row = t && t.closest ? t.closest(".item") : null;
  if (!row) return;
  const app = state.apps.find((a) => a.id === row.dataset.id);
  if (app) openRowCtxMenu(app, e.clientX, e.clientY);
});

document.addEventListener("mousedown", (e) => {
  if (!ctxMenuEl.hidden && !e.target.closest("#ctx-menu")) hideCtxMenu();
});

listEl.addEventListener("scroll", hideCtxMenu);
window.addEventListener("blur", hideCtxMenu);
window.addEventListener("resize", hideCtxMenu);

ctxMenuEl.addEventListener("click", (e) => {
  const btn = e.target.closest("[data-ctx]");
  if (!btn) return;
  const item = (ctxMenuEl._items || [])[Number(btn.dataset.ctx)];
  hideCtxMenu();
  if (item && item.run) item.run();
});

searchEl.addEventListener("input", () => renderList(true));

filtersEl.addEventListener("click", (e) => {
  const btn = e.target.closest(".seg");
  if (!btn) return;
  state.filter = btn.dataset.filter;
  for (const b of filtersEl.querySelectorAll(".seg")) {
    const active = b === btn;
    b.classList.toggle("is-active", active);
    b.setAttribute("aria-pressed", String(active));
  }
  renderList(true);
});

rowHeadEl.addEventListener("click", (e) => {
  const btn = e.target.closest(".sort-btn");
  if (!btn) return;
  const key = btn.dataset.sort;
  if (state.sortKey === key) {
    state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
  } else {
    state.sortKey = key;
    state.sortDir = key === "date" || key === "size" || key === "usage" ? "desc" : "asc";
  }
  updateSortUi();
  renderList(true);
});

refreshEl.addEventListener("click", runScan);

detailEl.addEventListener("click", (e) => {
  const unBtn = e.target.closest('[data-action="uninstall"]');
  if (unBtn && !unBtn.disabled) {
    const app = state.apps.find((a) => a.id === unBtn.dataset.id);
    if (app) openUninstall(app);
    return;
  }
  const queueBtn = e.target.closest('[data-action="queue"]');
  if (queueBtn) {
    const app = state.apps.find((a) => a.id === queueBtn.dataset.id);
    if (app) addToQueue(app);
    return;
  }
  const pathBtn = e.target.closest('[data-action="open-path"]');
  if (pathBtn) openAppPath(pathBtn.dataset.id, pathBtn.dataset.target);
});

btnQueue.addEventListener("click", () => {
  state.queueMessage = null;
  renderQueueModal();
});
btnHistory.addEventListener("click", openHistory);
btnDisk.addEventListener("click", openDiskModal);

fPublisher.addEventListener("change", () => {
  state.filters.publisher = fPublisher.value;
  renderList(true);
});
fDate.addEventListener("change", () => {
  state.filters.date = fDate.value;
  renderList(true);
});
fSize.addEventListener("change", () => {
  state.filters.size = fSize.value;
  renderList(true);
});
filterClear.addEventListener("click", () => {
  state.filters = { publisher: "", date: "", size: "" };
  state.filter = "all";
  searchEl.value = "";
  for (const b of filtersEl.querySelectorAll(".seg")) {
    const active = b.dataset.filter === "all";
    b.classList.toggle("is-active", active);
    b.setAttribute("aria-pressed", String(active));
  }
  renderList(true);
});

modalRootEl.addEventListener("click", (e) => {
  const diskRow = e.target.closest("[data-disk-app]");
  if (diskRow && isModalKind("disk")) {
    state.diskSelectedId = diskRow.dataset.diskApp;
    renderDiskModal();
    return;
  }
  const act = e.target.closest("[data-action]");
  if (act) {
    const action = act.dataset.action;
    if (action === "open-path") {
      openAppPath(act.dataset.id, act.dataset.target);
      return;
    }
    if (action === "uninstall" && !act.disabled) {
      const app = state.apps.find((a) => a.id === act.dataset.id);
      if (app) openUninstall(app);
      return;
    }
    if (action === "queue") {
      const app = state.apps.find((a) => a.id === act.dataset.id);
      if (app) addToQueue(app);
      return;
    }
    if (action === "set-lang") {
      if (I18N && act.dataset.value) I18N.setLang(act.dataset.value);
      return;
    }
    if (action === "clean-job-leftovers") {
      cleanJobLeftovers(act.dataset.job);
      return;
    }
    if (action === "queue-cancel") {
      cancelQueueRun();
      return;
    }
    if (action === "queue-remove") {
      state.queue = state.queue.filter((q) => !(q.appId === act.dataset.id && q.status === "pending"));
      state.queueMessage = null;
      updateQueueBadge();
      renderQueueModal();
      return;
    }
    if (action === "queue-clear-done") {
      state.queue = state.queue.filter((q) => q.status === "pending" || q.status === "running");
      state.queueMessage = null;
      updateQueueBadge();
      renderQueueModal();
      return;
    }
    if (action === "history-clear") {
      clearHistory();
      return;
    }
    if (action === "set-theme") {
      setAppearance({ theme: act.dataset.value });
      renderSettingsModal();
      return;
    }
    if (action === "set-material") {
      setAppearance({ material: act.dataset.value });
      renderSettingsModal();
      return;
    }
    if (action === "set-accent") {
      setAppearance({ accent: act.dataset.value });
      renderSettingsModal();
      return;
    }
    if (action === "set-bg") {
      setAppearance({ bg: act.dataset.value });
      renderSettingsModal();
      return;
    }
    if (action === "appearance-reset") {
      setAppearance({ ...DEFAULT_APPEARANCE });
      renderSettingsModal();
      return;
    }
    if (action === "check-update") {
      checkForUpdate(true);
      return;
    }
    if (action === "open-release") {
      if (tauriInvoke) tauriInvoke("open_release_page").catch(() => {});
      return;
    }
  }
  if (e.target.closest("#queue-start")) {
    processQueue();
    return;
  }
  if (e.target.closest("#update-install")) {
    startUpdate();
    return;
  }
  if (e.target.closest("[data-modal-close]")) {
    closeModal();
    return;
  }
  if (e.target === modalRootEl) {
    closeModal();
    return;
  }
  if (e.target.closest("#modal-confirm")) startUninstall();
  if (e.target.closest("#modal-confirm-self")) startSelfUninstall();
});

modalRootEl.addEventListener("input", (e) => {
  const t = e.target;
  if (!t || !t.id) return;
  if (t.id === "set-intensity") {
    const v = Number(t.value);
    const lab = document.getElementById("set-intensity-val");
    if (lab) lab.textContent = v + "%";
    setAppearance({ intensity: v });
  } else if (t.id === "set-panel") {
    const v = Number(t.value);
    const lab = document.getElementById("set-panel-val");
    if (lab) lab.textContent = v + "%";
    setAppearance({ panel: v });
  } else if (t.id === "set-accent") {
    setAppearance({ accent: t.value });
    const lab = document.getElementById("set-accent-val");
    if (lab) lab.textContent = t.value;
  } else if (t.id === "set-bg") {
    setAppearance({ bg: t.value });
    const lab = document.getElementById("set-bg-val");
    if (lab) lab.textContent = t.value;
  }
});

modalRootEl.addEventListener("change", (e) => {
  if (e.target.id === "modal-silent" && state.pending) {
    const cmd = document.getElementById("modal-cmd");
    if (cmd) cmd.textContent = commandFor(state.pending, e.target.checked);
  }
  if (e.target.id === "set-queue-restore") {
    state.queueRestore = e.target.checked;
    saveQueueRestore();
    for (const q of state.queue) {
      if (q.status === "pending") q.restorePoint = e.target.checked;
    }
  }
  if (e.target.id === "set-queue-keep") {
    state.queueKeep = e.target.checked;
    saveQueueKeep();
    saveQueue();
  }
  if (e.target.id === "queue-restore") {
    state.queueRestore = e.target.checked;
    saveQueueRestore();
    for (const q of state.queue) {
      if (q.status === "pending") q.restorePoint = e.target.checked;
    }
  }
});

document.addEventListener("keydown", (e) => {
  if (!ctxMenuEl.hidden && e.key === "Escape") {
    e.preventDefault();
    hideCtxMenu();
    return;
  }
  if (!modalRootEl.hidden) {
    if (e.key === "Escape") {
      e.preventDefault();
      closeModal();
    }
    return;
  }

  const typing = e.target instanceof HTMLInputElement;
  const key = e.key.toLowerCase();

  if ((e.ctrlKey || e.metaKey) && key === "k") {
    e.preventDefault();
    searchEl.focus();
    searchEl.select();
    return;
  }
  if (e.key === "/" && !typing) {
    e.preventDefault();
    searchEl.focus();
    return;
  }
  if (e.key === "Escape" && typing) {
    if (searchEl.value) {
      searchEl.value = "";
      renderList(true);
    } else {
      searchEl.blur();
    }
    return;
  }
  if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !typing && state.filtered.length) {
    e.preventDefault();
    const idx = state.filtered.findIndex((a) => a.id === state.selectedId);
    let next;
    if (e.key === "ArrowDown") next = idx < 0 ? 0 : Math.min(idx + 1, state.filtered.length - 1);
    else next = idx <= 0 ? 0 : idx - 1;
    selectApp(state.filtered[next].id, { scroll: true, force: true });
  }
});

/* Controles de la ventana (barra de titulo propia) */
if (appWindow) {
  const syncMax = async () => {
    try {
      appEl.classList.toggle("maximized", await appWindow.isMaximized());
    } catch (e) {
      /* sin permiso o ventana cerrada */
    }
  };
  document.getElementById("win-min").addEventListener("click", () => appWindow.minimize());
  document.getElementById("win-max").addEventListener("click", async () => {
    await appWindow.toggleMaximize();
    syncMax();
  });
  document.getElementById("win-close").addEventListener("click", () => appWindow.close());
  window.addEventListener("resize", syncMax);
  syncMax();
}

renderDetail(null);
chip(chipCache, t("Caché: —"));
chip(chipScan, t("Registro: —"));
chip(chipVisible, t("Visible en —"));
chip(chipCount, "— apps");
chip(chipSize, t("Tamaño: —"));
updateSortUi();
initAppearance();
state.queueRestore = loadQueueRestore();
state.queueKeep = loadQueueKeep();
state.queue = loadQueue();
updateQueueBadge();
boot();
