/* Prometheus Könyvtár – közös mag: állapot, fordítás, API, ikonok, ablakok. */
'use strict';

const API = '/api';
const LANGS = [
  { code: 'hu', short: 'HU', name: 'Magyar' },
  { code: 'uk', short: 'UA', name: 'Українська' },
  { code: 'en', short: 'EN', name: 'English' },
];

const state = {
  lang: 'hu',
  dict: {},
  settings: null,
  categories: [],
  version: '',
  counts: { overdue: 0 },
};

/* ------------------------------------------------------------ segédfüggvények */

function t(key) { return state.dict[key] || key; }

function esc(value) {
  return String(value === null || value === undefined ? '' : value)
    .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

function dash(value) {
  const v = value === null || value === undefined ? '' : String(value);
  return v.trim() === '' ? '<span class="muted">—</span>' : esc(v);
}

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

function debounce(fn, ms = 250) {
  let timer;
  return (...args) => { clearTimeout(timer); timer = setTimeout(() => fn(...args), ms); };
}

/** "2024-05-01T10:20:30…" → "2024-05-01" */
function fmtDate(value) { return value ? String(value).slice(0, 10) : ''; }

function nameOf(item, lang = state.lang) {
  if (!item) return '';
  return item[`name_${lang}`] || item[`category_${lang}`] || item.name_hu || item.category_hu || '';
}

function categoryLabel(prefix) {
  if (!prefix) return '';
  const cat = state.categories.find((c) => c.prefix === prefix);
  return cat ? nameOf(cat) : prefix;
}

/* ------------------------------------------------------------------- ikonok */

const ICONS = {
  dashboard: '<rect x="3" y="3" width="7" height="9" rx="1.5"/><rect x="14" y="3" width="7" height="5" rx="1.5"/><rect x="14" y="12" width="7" height="9" rx="1.5"/><rect x="3" y="16" width="7" height="5" rx="1.5"/>',
  catalog: '<path d="M4 5a2 2 0 0 1 2-2h12v16H6a2 2 0 0 0-2 2z"/><path d="M4 19V5"/><path d="M9 7h6M9 11h6"/>',
  circulation: '<path d="M17 2l4 4-4 4"/><path d="M3 11V9a3 3 0 0 1 3-3h15"/><path d="M7 22l-4-4 4-4"/><path d="M21 13v2a3 3 0 0 1-3 3H3"/>',
  members: '<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0"/><path d="M16 4.6a3.5 3.5 0 0 1 0 6.8M18 14.2a6.5 6.5 0 0 1 3.5 5.8"/>',
  reports: '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',
  import: '<path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M21 21l-4.3-4.3"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  edit: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>',
  trash: '<path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>',
  tag: '<path d="M20.6 13.4l-7.2 7.2a2 2 0 0 1-2.8 0L3 13V3h10l7.6 7.6a2 2 0 0 1 0 2.8z"/><circle cx="7.5" cy="7.5" r="1.2"/>',
  print: '<path d="M6 9V3h12v6"/><rect x="3" y="9" width="18" height="9" rx="2"/><path d="M6 14h12v7H6z"/>',
  close: '<path d="M18 6L6 18M6 6l12 12"/>',
  menu: '<path d="M3 6h18M3 12h18M3 18h18"/>',
  check: '<path d="M20 6L9 17l-5-5"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  alert: '<path d="M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/>',
  book: '<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5z"/><path d="M4 19.5V22h16"/>',
  download: '<path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 21h16"/>',
  upload: '<path d="M12 15V3M7 8l5-5 5 5"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  filter: '<path d="M3 5h18l-7 8v6l-4-2v-4z"/>',
  chevL: '<path d="M15 6l-6 6 6 6"/>',
  chevR: '<path d="M9 6l6 6-6 6"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  moon: '<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
  swap: '<path d="M7 4L3 8l4 4M3 8h14M17 20l4-4-4-4M21 16H7"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
};

function icon(name) {
  return `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name] || ''}</svg>`;
}

/* ------------------------------------------------------------------ üzenetek */

function toast(message, isError) {
  const host = $('#toasts');
  const node = document.createElement('div');
  node.className = 'toast' + (isError ? ' error' : '');
  node.innerHTML = `${icon(isError ? 'alert' : 'check')}<span>${esc(message)}</span>`;
  host.appendChild(node);
  setTimeout(() => node.remove(), isError ? 6000 : 3200);
}

/* -------------------------------------------------------------------- API */

async function errorMessage(res) {
  try {
    const payload = await res.json();
    const info = payload && payload.error;
    if (info && info.messages) {
      const base = info.messages[state.lang] || info.messages.hu || res.statusText;
      return info.detail ? `${base} (${info.detail})` : base;
    }
  } catch (_) { /* nem JSON válasz */ }
  return `${res.status} ${res.statusText}`;
}

async function api(path, { method = 'GET', body } = {}) {
  const init = { method, headers: {} };
  if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  let res;
  try { res = await fetch(API + path, init); }
  catch (_) { throw new Error(t('err_io')); }
  if (!res.ok) throw new Error(await errorMessage(res));
  if (res.status === 204) return null;
  return res.json();
}

async function apiForm(path, formData) {
  const res = await fetch(API + path, { method: 'POST', body: formData });
  if (!res.ok) throw new Error(await errorMessage(res));
  return res.json();
}

function qs(params) {
  const p = new URLSearchParams();
  Object.entries(params).forEach(([k, v]) => {
    if (v !== '' && v !== null && v !== undefined) p.set(k, v);
  });
  const s = p.toString();
  return s ? `?${s}` : '';
}

/** Műveletet futtat, a hibát toastként jelzi. Igaz, ha sikerült. */
async function attempt(fn, successKey) {
  try {
    const result = await fn();
    if (successKey) toast(t(successKey));
    // A 204-es (üres) válasz is sikeres művelet: null helyett igaz értéket adunk.
    return result === undefined || result === null ? true : result;
  } catch (err) {
    toast(err.message, true);
    return false;
  }
}

/* ------------------------------------------------------------ fordítás, téma */

async function loadDictionary(lang) {
  state.dict = await fetch(`${API}/i18n/${lang}`).then((r) => r.json());
  state.lang = lang;
  document.documentElement.lang = lang;
  try { localStorage.setItem('prometheus.lang', lang); } catch (_) { /* privát mód */ }
}

function applyStaticTranslations() {
  $$('[data-i18n]').forEach((node) => { node.textContent = t(node.dataset.i18n); });
  $('#global-search').placeholder = t('search_placeholder');
  $('#menu-btn').setAttribute('aria-label', t('menu'));
  if (state.settings && state.settings.library_name) {
    $('#brand-name').textContent = state.settings.library_name;
    document.title = state.settings.library_name;
  } else {
    document.title = t('app_name');
  }
}

function getTheme() {
  try { return localStorage.getItem('prometheus.theme') || 'auto'; } catch (_) { return 'auto'; }
}

function setTheme(mode) {
  try { localStorage.setItem('prometheus.theme', mode); } catch (_) { /* privát mód */ }
  if (mode === 'auto') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = mode;
  renderThemeSwitch();
}

function renderThemeSwitch() {
  const current = getTheme();
  const items = [['light', 'sun', 'theme_light'], ['auto', 'info', 'theme_auto'], ['dark', 'moon', 'theme_dark']];
  $('#theme-switch').innerHTML = items.map(([mode, ico, key]) =>
    `<button type="button" data-theme-mode="${mode}" aria-pressed="${current === mode}" title="${esc(t(key))}" aria-label="${esc(t(key))}">${icon(ico)}</button>`).join('');
}

function renderLangSwitch() {
  $('#lang-switch').innerHTML = LANGS.map((l) =>
    `<button type="button" data-lang="${l.code}" aria-pressed="${state.lang === l.code}" title="${esc(l.name)}">${l.short}</button>`).join('');
}

/* ------------------------------------------------------- párbeszéd / panel */

let dialogCounter = 0;

/**
 * Natív <dialog> megnyitása.
 * options: { title, body, footer, drawer, small, onClose }
 * Visszaadja a <dialog> elemet; `dlg.close()` bezárja és eltávolítja.
 */
function openDialog({ title, body, footer = '', drawer = false, small = false, onClose }) {
  const dlg = document.createElement('dialog');
  dlg.id = `dlg-${++dialogCounter}`;
  dlg.className = (drawer ? 'drawer ' : '') + (small ? 'small' : '');
  dlg.innerHTML = `
    <div class="dlg-head"><h2>${esc(title)}</h2>
      <button type="button" class="btn btn-ghost btn-icon" data-close aria-label="${esc(t('close'))}">${icon('close')}</button></div>
    <div class="dlg-body">${body}</div>
    ${footer ? `<div class="dlg-foot">${footer}</div>` : ''}`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => { dlg.remove(); if (onClose) onClose(); });
  dlg.addEventListener('click', (e) => {
    if (e.target === dlg || e.target.closest('[data-close]')) dlg.close();
  });
  dlg.showModal();
  return dlg;
}

function closeAllDialogs() {
  $$('dialog[open]').forEach((d) => d.close());
}

function confirmDialog(message, { danger = false, okLabel } = {}) {
  return new Promise((resolve) => {
    let answer = false;
    const dlg = openDialog({
      title: t('confirm_title'),
      small: true,
      body: `<p style="margin:0">${esc(message)}</p>`,
      footer: `<button type="button" class="btn" data-close>${esc(t('cancel'))}</button>
               <button type="button" class="btn ${danger ? 'btn-danger' : 'btn-primary'}" id="confirm-ok">${esc(okLabel || t('yes'))}</button>`,
      onClose: () => resolve(answer),
    });
    $('#confirm-ok', dlg).addEventListener('click', () => { answer = true; dlg.close(); });
    $('#confirm-ok', dlg).focus();
  });
}

/* ----------------------------------------------------------- közös részletek */

const STATUS_CLASS = { available: 'ok', borrowed: 'warn', damaged: 'danger', lost: 'danger', archived: '' };

function statusBadge(status) {
  return `<span class="badge ${STATUS_CLASS[status] || ''}">${esc(t('status_' + status))}</span>`;
}

function emptyState(message, ico = 'search') {
  return `<div class="empty">${icon(ico)}<div>${esc(message)}</div></div>`;
}

function skeleton(rows = 5) {
  return `<div class="card" aria-busy="true">${'<div class="skeleton"></div>'.repeat(rows)}</div>`;
}

/** Dátum alapú lejárati jelvény (napok a mai naptól). */
function dueBadge(daysLeft) {
  if (daysLeft < 0) return `<span class="badge danger">${esc(t('overdue_days'))}: ${-daysLeft} ${esc(t('days'))}</span>`;
  if (daysLeft === 0) return `<span class="badge warn">${esc(t('due_date'))}: 0</span>`;
  return `<span class="badge ${daysLeft <= (state.settings?.due_soon_days || 3) ? 'warn' : 'info'}">${daysLeft} ${esc(t('days'))}</span>`;
}

function daysBetween(todayStr, dueStr) {
  const a = Date.parse(fmtDate(todayStr) + 'T00:00:00Z');
  const b = Date.parse(fmtDate(dueStr) + 'T00:00:00Z');
  return Math.round((b - a) / 86400000);
}

function pagerHtml(page, totalPages, total, perPage) {
  const from = total === 0 ? 0 : (page - 1) * perPage + 1;
  const to = Math.min(total, page * perPage);
  return `<div class="pager">
    <span>${esc(t('showing'))} <b>${from}–${to}</b> ${esc(t('of'))} <b>${total}</b></span>
    <span class="pages">
      <select data-per-page aria-label="${esc(t('per_page'))}">${[25, 50, 100].map((n) => `<option value="${n}"${n === perPage ? ' selected' : ''}>${n} / ${esc(t('page'))}</option>`).join('')}</select>
      <button type="button" class="btn btn-sm btn-icon" data-page="${page - 1}" ${page <= 1 ? 'disabled' : ''} aria-label="${esc(t('previous'))}">${icon('chevL')}</button>
      <span>${page} / ${Math.max(1, totalPages)}</span>
      <button type="button" class="btn btn-sm btn-icon" data-page="${page + 1}" ${page >= totalPages ? 'disabled' : ''} aria-label="${esc(t('next'))}">${icon('chevR')}</button>
    </span></div>`;
}

function formToObject(form) {
  const out = {};
  new FormData(form).forEach((v, k) => { out[k] = typeof v === 'string' ? v.trim() : v; });
  return out;
}

const numOrNull = (v) => (v === '' || v === undefined || v === null || Number.isNaN(Number(v)) ? null : Number(v));
const strOrNull = (v) => (v === '' || v === undefined || v === null ? null : v);

/* ------------------------------------------------------------------ foglalások */

/** A mai nap helyi időzóna szerint (ÉÉÉÉ-HH-NN). */
const localToday = () => new Date().toLocaleDateString('sv-SE');

/** Foglalás állapotjelvénye: félretett (határidővel) vagy várólista-sorszám. */
function reservationBadge(r) {
  if (r.status === 'ready') {
    const late = r.hold_until && daysBetween(localToday(), r.hold_until) < 0;
    return `<span class="badge ${late ? 'danger' : 'info'}">${esc(t('reservation_ready'))} · ${esc(t('hold_until'))}: ${esc(fmtDate(r.hold_until))}</span>`;
  }
  return `<span class="badge">${esc(t('reservation_waiting'))} · #${r.queue_position}</span>`;
}

/** Figyelmeztető ablak: a könyvet félre kell tenni az előjegyzőnek. */
function showReservationAlert(r) {
  const contact = [r.member_phone, r.member_email].filter(Boolean).map(esc).join(' · ');
  const dlg = openDialog({
    title: t('reservation_alert_title'),
    small: true,
    body: `<p style="margin:0 0 12px">${esc(t('reservation_alert_text'))}</p>
      <div class="card card-pad" style="border-color:var(--info)">
        <div style="font-size:1.05rem"><b>${esc(r.member_name)}</b> <span class="mono muted">${esc(r.member_card)}</span></div>
        ${contact ? `<div style="margin-top:4px">${contact}</div>` : ''}
        <hr style="border:0;border-top:1px solid var(--border);margin:12px 0">
        <div><b>${esc(r.book_title)}</b> <span class="mono muted">${esc(r.location_code || '')}</span></div>
        <div class="muted" style="margin-top:4px">${esc(t('hold_until'))}: <b>${esc(fmtDate(r.hold_until))}</b></div>
      </div>`,
    footer: `<button type="button" class="btn btn-primary" data-close>OK</button>`,
  });
  $('[data-close].btn-primary', dlg).focus();
}

/** Visszavétel; ha a könyvre van várakozó, figyelmeztető ablakot nyit. Igaz, ha sikerült. */
async function returnLoan(loanId) {
  const res = await attempt(() => api(`/loans/${loanId}/return`, { method: 'POST', body: {} }), 'loan_returned');
  if (!res) return false;
  if (res.reservation) showReservationAlert(res.reservation);
  return true;
}

/** Foglalás lemondása megerősítéssel; ha a következő várakozó előlépett, jelzi. */
async function cancelReservation(id) {
  if (!(await confirmDialog(t('confirm_cancel_reservation'), { danger: true, okLabel: t('delete') }))) return false;
  const res = await attempt(() => api(`/reservations/${id}/cancel`, { method: 'POST' }), 'reservation_cancelled');
  if (!res) return false;
  if (res.promoted) showReservationAlert(res.promoted);
  return true;
}

/** A félretett könyv kiadása az előjegyzőnek. */
function lendReservation(r) {
  return attempt(() => api('/loans', { method: 'POST', body: { book_id: r.book_id, member_id: r.member_id } }), 'loan_created');
}
