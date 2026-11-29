/* Prometheus Könyvtár – háromnyelvű (hu / uk / en) egyoldalas felület. */
'use strict';

const API = '/api';
const LANG_KEY = 'prometheus.lang';
const LANGS = [
  { code: 'hu', name: 'Magyar', flag: '🇭🇺' },
  { code: 'uk', name: 'Українська', flag: '🇺🇦' },
  { code: 'en', name: 'English', flag: '🇬🇧' },
];

const state = {
  lang: 'hu',
  dict: {},
  view: 'dashboard',
  catalog: { filter: { q: '', category: '', status: '', year_from: '', year_to: '', sort_by: 'location_code', sort_dir: 'asc' }, page: 1, per_page: 25, total: 0, totalPages: 0 },
  members: { q: '', page: 1, total: 0 },
  circulation: { tab: 'active', data: null, pick: { book: null, member: null }, bookResults: null, memberResults: null },
  categories: [],
  settings: null,
};

/* ------------------------------------------------------------------ helpers */

function t(key) {
  return state.dict[key] || key;
}

function esc(value) {
  return String(value === null || value === undefined ? '' : value)
    .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

function dash(value) {
  const v = value === null || value === undefined ? '' : String(value);
  return v.trim() === '' ? '—' : esc(v);
}

function toast(message, isError) {
  const node = document.getElementById('toast');
  node.textContent = message;
  node.classList.toggle('error', !!isError);
  node.hidden = false;
  clearTimeout(toast._timer);
  toast._timer = setTimeout(() => { node.hidden = true; }, 3200);
}

async function api(path, { method = 'GET', body } = {}) {
  const init = { method, headers: {} };
  if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  const res = await fetch(API + path, init);
  if (!res.ok) throw new Error(await errorMessage(res));
  if (res.status === 204) return null;
  return res.json();
}

async function apiForm(path, formData) {
  const res = await fetch(API + path, { method: 'POST', body: formData });
  if (!res.ok) throw new Error(await errorMessage(res));
  return res.json();
}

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

async function guard(fn) {
  try { await fn(); } catch (error) { toast(error.message, true); }
}

/* -------------------------------------------------------------------- i18n */

async function loadDictionary(lang) {
  const dict = await api(`/i18n/${lang}`);
  state.dict = dict;
  state.lang = lang;
  localStorage.setItem(LANG_KEY, lang);
  document.documentElement.lang = lang;
  applyStaticTranslations();
}

function applyStaticTranslations() {
  document.querySelectorAll('[data-i18n]').forEach((node) => {
    node.textContent = t(node.dataset.i18n);
  });
  const switchNode = document.getElementById('lang-switch');
  switchNode.innerHTML = LANGS.map((l) =>
    `<button data-lang="${l.code}" class="${l.code === state.lang ? 'active' : ''}" title="${esc(l.name)}">${l.flag} ${esc(l.name)}</button>`
  ).join('');
}

function initialLanguage() {
  const stored = localStorage.getItem(LANG_KEY);
  if (stored && LANGS.some((l) => l.code === stored)) return stored;
  const nav = (navigator.language || 'hu').slice(0, 2).toLowerCase();
  return LANGS.some((l) => l.code === nav) ? nav : 'hu';
}

/* -------------------------------------------------------------- navigation */

function setActiveTab(view) {
  document.querySelectorAll('#tabs .tab').forEach((tab) => {
    tab.classList.toggle('active', tab.dataset.view === view);
  });
}

async function show(view) {
  state.view = view;
  setActiveTab(view);
  const host = document.getElementById('view');
  host.innerHTML = `<p class="loading">${esc(t('loading'))}</p>`;
  await guard(async () => {
    switch (view) {
      case 'dashboard': return renderDashboard(host);
      case 'catalog': return renderCatalog(host);
      case 'circulation': return renderCirculation(host);
      case 'members': return renderMembers(host);
      case 'reports': return renderReports(host);
      case 'import': return renderImport(host);
      case 'settings': return renderSettings(host);
      default: return renderDashboard(host);
    }
  });
}

/* --------------------------------------------------------------- dashboard */

async function renderDashboard(host) {
  const data = await api('/dashboard');
  const s = data.stats;

  const cards = [
    ['stat_total_books', s.total_books, ''],
    ['stat_available', s.available_books, 'ok'],
    ['stat_borrowed', s.borrowed_books, 'warn'],
    ['stat_overdue', s.overdue_loans, s.overdue_loans > 0 ? 'danger' : ''],
    ['stat_due_soon', s.due_soon_loans, s.due_soon_loans > 0 ? 'warn' : ''],
    ['stat_members', s.total_members, ''],
    ['stat_active_members', s.active_members, ''],
    ['stat_categories', s.total_categories, ''],
    ['stat_damaged', s.damaged_books, ''],
    ['stat_lost', s.lost_books, ''],
    ['stat_archived', s.archived_books, ''],
  ];

  const max = Math.max(1, ...data.by_category.map((c) => c.total));

  host.innerHTML = `
    <h2>${esc(t('dashboard_title'))}</h2>
    <div class="grid stats">
      ${cards.map(([key, value, tone]) => `
        <div class="card">
          <div class="label">${esc(t(key))}</div>
          <div class="value ${tone}">${value}</div>
        </div>`).join('')}
    </div>

    <h3>${esc(t('breakdown_by_category'))}</h3>
    <div class="card">
      <div class="bars">
        ${data.by_category.map((c) => `
          <div class="bar-row">
            <div class="name" title="${esc(c.name_uk)}">${esc(state.lang === 'hu' ? c.name_hu : state.lang === 'uk' ? c.name_uk : c.name_en)} <span class="badge">${esc(c.prefix)}</span></div>
            <div class="bar"><span style="width:${Math.round((c.total / max) * 100)}%"></span></div>
            <div class="count">${c.total}</div>
          </div>`).join('') || `<p class="hint">${esc(t('no_results'))}</p>`}
      </div>
    </div>

    <div class="grid two" style="margin-top:22px">
      <div>
        <h3>${esc(t('warnings_overdue'))}</h3>
        ${warningTable(data.overdue, true)}
      </div>
      <div>
        <h3>${esc(t('warnings_due_soon'))}</h3>
        ${warningTable(data.due_soon, false)}
      </div>
    </div>`;
}

function warningTable(rows, overdue) {
  if (!rows.length) return `<div class="card"><p class="hint">${esc(t('no_warnings'))}</p></div>`;
  return `<div class="card" style="padding:0;overflow:auto">
    <table>
      <thead><tr>
        <th>${esc(t('title'))}</th>
        <th>${esc(t('location_code'))}</th>
        <th>${esc(t('member'))}</th>
        <th class="num">${esc(overdue ? t('overdue_days') : t('days_remaining'))}</th>
      </tr></thead>
      <tbody>
        ${rows.map((r) => `
          <tr>
            <td>${dash(r.title)}</td>
            <td class="mono">${dash(r.location_code)}</td>
            <td>${dash(r.member_name)}<br><span class="hint">${dash(r.card_number)}</span></td>
            <td class="num ${overdue ? 'danger' : ''}">${overdue ? Math.abs(r.days_left) : r.days_left}</td>
          </tr>`).join('')}
      </tbody>
    </table>
  </div>`;
}

/* ----------------------------------------------------------------- catalog */

async function ensureCategories() {
  if (!state.categories.length) {
    const data = await api('/categories');
    state.categories = data.items;
  }
  return state.categories;
}

function categoryOptions(selected) {
  return state.categories.map((c) =>
    `<option value="${esc(c.prefix)}" ${c.prefix === selected ? 'selected' : ''}>${esc(c.prefix)} – ${esc(state.lang === 'hu' ? c.name_hu : state.lang === 'uk' ? c.name_uk : c.name_en)}</option>`
  ).join('');
}

function statusOptions(selected) {
  const keys = ['available', 'borrowed', 'damaged', 'lost', 'archived'];
  return keys.map((k) =>
    `<option value="${k}" ${k === selected ? 'selected' : ''}>${esc(t(`status_${k}`))}</option>`
  ).join('');
}

async function renderCatalog(host, keepScroll) {
  const scroll = keepScroll ? window.scrollY : 0;
  await ensureCategories();
  const f = state.catalog.filter;
  const params = new URLSearchParams();
  Object.entries(f).forEach(([k, v]) => { if (v !== '' && v !== null && v !== undefined) params.set(k, v); });
  params.set('page', state.catalog.page);
  params.set('per_page', state.catalog.per_page);

  const data = await api(`/books?${params}`);
  state.catalog.total = data.total;
  state.catalog.totalPages = data.total_pages;

  host.innerHTML = `
    <h2>${esc(t('catalog_title'))}</h2>
    <form class="toolbar" id="catalog-filter" onsubmit="return false">
      <div class="field" style="flex:1 1 260px">
        <label>${esc(t('search'))}</label>
        <input type="search" name="q" value="${esc(f.q)}" placeholder="${esc(t('search_placeholder'))}">
      </div>
      <div class="field">
        <label>${esc(t('category'))}</label>
        <select name="category">
          <option value="">${esc(t('all'))}</option>
          ${categoryOptions(f.category)}
        </select>
      </div>
      <div class="field">
        <label>${esc(t('status'))}</label>
        <select name="status">
          <option value="">${esc(t('all'))}</option>
          ${statusOptions(f.status)}
        </select>
      </div>
      <div class="field" style="width:96px"><label>${esc(t('year_from'))}</label><input type="number" name="year_from" value="${esc(f.year_from)}" min="1000" max="2999"></div>
      <div class="field" style="width:96px"><label>${esc(t('year_to'))}</label><input type="number" name="year_to" value="${esc(f.year_to)}" min="1000" max="2999"></div>
      <div class="field">
        <label>${esc(t('sort_by'))}</label>
        <select name="sort_by">
          ${[['location_code', 'location_code'], ['title', 'title'], ['author', 'author'], ['publish_year', 'publish_year'], ['page_count', 'page_count'], ['isbn', 'isbn'], ['status', 'status'], ['legacy_id', 'legacy_id']]
            .map(([v, k]) => `<option value="${v}" ${f.sort_by === v ? 'selected' : ''}>${esc(t(k))}</option>`).join('')}
        </select>
      </div>
      <div class="field">
        <label>&nbsp;</label>
        <select name="sort_dir">
          <option value="asc" ${f.sort_dir === 'asc' ? 'selected' : ''}>A→Z</option>
          <option value="desc" ${f.sort_dir === 'desc' ? 'selected' : ''}>Z→A</option>
        </select>
      </div>
      <button class="btn primary" data-action="catalog-search">${esc(t('search'))}</button>
      <button class="btn" data-action="catalog-reset">${esc(t('reset'))}</button>
      <button class="btn" data-action="book-new">+ ${esc(t('new_book'))}</button>
      <button class="btn" data-action="export" data-format="books">${esc(t('export_catalog'))}</button>
    </form>

    <div class="card" style="padding:0;overflow:auto">
      <table>
        <thead><tr>
          <th>${esc(t('location_code'))}</th>
          <th>${esc(t('title'))}</th>
          <th>${esc(t('author'))}</th>
          <th>${esc(t('publisher'))}</th>
          <th class="num">${esc(t('publish_year'))}</th>
          <th class="num">${esc(t('page_count'))}</th>
          <th>${esc(t('isbn'))}</th>
          <th>${esc(t('status'))}</th>
          <th>${esc(t('actions'))}</th>
        </tr></thead>
        <tbody>
          ${data.items.map((row) => {
            const b = row.book;
            const cat = state.lang === 'hu' ? row.category_hu : state.lang === 'uk' ? row.category_uk : row.category_en;
            return `<tr>
              <td class="mono">${dash(b.location_code)}${cat ? `<br><span class="hint">${esc(cat)}</span>` : ''}</td>
              <td>${dash(b.title)}${b.note ? `<br><span class="hint">${esc(b.note)}</span>` : ''}</td>
              <td>${dash(b.author)}</td>
              <td>${dash(b.publisher)}</td>
              <td class="num">${b.publish_year ?? '—'}</td>
              <td class="num">${b.page_count ?? '—'}</td>
              <td class="mono">${dash(b.isbn)}</td>
              <td><span class="badge ${esc(b.status)}">${esc(t(`status_${b.status}`))}</span></td>
              <td style="white-space:nowrap">
                <button class="btn tiny" data-action="book-edit" data-id="${b.id}">${esc(t('edit'))}</button>
                <button class="btn tiny" data-action="book-dup" data-id="${b.id}">${esc(t('duplicate_book'))}</button>
                <button class="btn tiny" data-action="book-status" data-id="${b.id}">${esc(t('status'))}</button>
                <button class="btn tiny" data-action="book-label" data-id="${b.id}">${esc(t('print_label'))}</button>
                <button class="btn tiny danger" data-action="book-delete" data-id="${b.id}">${esc(t('delete'))}</button>
              </td>
            </tr>`;
          }).join('') || `<tr><td colspan="9"><p class="hint">${esc(t('no_results'))}</p></td></tr>`}
        </tbody>
      </table>
    </div>

    <div class="pager">
      <button class="btn" data-action="catalog-page" data-page="${state.catalog.page - 1}" ${state.catalog.page <= 1 ? 'disabled' : ''}>${esc(t('previous'))}</button>
      <span>${esc(t('page'))} ${state.catalog.page} / ${Math.max(1, state.catalog.totalPages)}</span>
      <span class="spacer"></span>
      <span class="hint">${esc(t('total'))}: ${state.catalog.total}</span>
      <button class="btn" data-action="catalog-page" data-page="${state.catalog.page + 1}" ${state.catalog.page >= state.catalog.totalPages ? 'disabled' : ''}>${esc(t('next'))}</button>
    </div>`;

  if (keepScroll) window.scrollTo(0, scroll);
}

function readCatalogFilter() {
  const form = document.getElementById('catalog-filter');
  const fd = new FormData(form);
  state.catalog.filter = {
    q: (fd.get('q') || '').trim(),
    category: fd.get('category') || '',
    status: fd.get('status') || '',
    year_from: fd.get('year_from') || '',
    year_to: fd.get('year_to') || '',
    sort_by: fd.get('sort_by') || 'location_code',
    sort_dir: fd.get('sort_dir') || 'asc',
  };
}

/* ----------------------------------------------------------- book dialogs */

function openDialog(title, bodyHtml, footHtml) {
  const existing = document.getElementById('app-dialog');
  if (existing) existing.remove();
  const dialog = document.createElement('dialog');
  dialog.id = 'app-dialog';
  dialog.innerHTML = `
    <div class="dialog-head">
      <strong>${esc(title)}</strong>
      <button class="btn tiny" data-action="dialog-close">✕</button>
    </div>
    <div class="dialog-body">${bodyHtml}</div>
    <div class="dialog-foot">${footHtml || ''}</div>`;
  document.body.appendChild(dialog);
  dialog.showModal();
  return dialog;
}

function closeDialog() {
  const dialog = document.getElementById('app-dialog');
  if (dialog) dialog.remove();
}

async function bookFormDialog(book) {
  await ensureCategories();
  const isNew = !book;
  const b = book || {};
  openDialog(isNew ? t('new_book') : t('edit_book'), `
    <div class="field full">
      <label>${esc(t('title'))}</label>
      <input id="f-title" value="${esc(b.title || '')}">
    </div>
    <div class="field"><label>${esc(t('author'))}</label><input id="f-author" value="${esc(b.author || '')}"></div>
    <div class="field"><label>${esc(t('publisher'))}</label><input id="f-publisher" value="${esc(b.publisher || '')}"></div>
    <div class="field"><label>${esc(t('publish_year'))}</label><input id="f-year" type="number" min="1000" max="2999" value="${esc(b.publish_year ?? '')}"></div>
    <div class="field"><label>${esc(t('page_count'))}</label><input id="f-pages" type="number" min="1" max="20000" value="${esc(b.page_count ?? '')}"></div>
    <div class="field"><label>${esc(t('illustrator'))}</label><input id="f-illust" value="${esc(b.illustrator || '')}"></div>
    <div class="field"><label>${esc(t('isbn'))}</label><input id="f-isbn" value="${esc(b.isbn || '')}"></div>
    <div class="field"><label>${esc(t('status'))}</label><select id="f-status">${statusOptions(b.status || 'available')}</select></div>
    <div class="field">
      <label>${esc(t('category'))}</label>
      <select id="f-category">
        <option value="">—</option>
        ${categoryOptions(b.category_prefix || '')}
      </select>
    </div>
    <div class="field">
      <label>${esc(t('location_code'))}</label>
      <input id="f-loc" value="${esc(b.location_code || '')}">
      <button class="btn tiny" data-action="suggest-location">${esc(t('next_free_location'))}</button>
    </div>
    <div class="field"><label>${esc(t('legacy_id'))}</label><input id="f-legacy" type="number" value="${esc(b.legacy_id ?? '')}"></div>
    <div class="field full"><label>${esc(t('note'))}</label><textarea id="f-note" rows="2">${esc(b.note || '')}</textarea></div>
  `, isNew ? `
    <button class="btn" data-action="dialog-close">${esc(t('cancel'))}</button>
    <button class="btn primary" data-action="book-save" data-id="">${esc(t('save'))}</button>
  ` : `
    <button class="btn danger" data-action="book-delete" data-id="${b.id}">${esc(t('delete'))}</button>
    <span style="flex:1"></span>
    <button class="btn" data-action="dialog-close">${esc(t('cancel'))}</button>
    <button class="btn primary" data-action="book-save" data-id="${b.id}">${esc(t('save'))}</button>
  `);
}

// Könyv törlésének megerősítése a címmel (üres címnél a jelzettel).
function deleteBookConfirm(id) {
  const title = (document.getElementById('f-title') || {}).value || '';
  const fallback = t('location_code') + ' ' + id;
  return t('confirm_delete_book').replace('{title}', title.trim() || fallback);
}

function bookPayloadFromForm() {
  const value = (id) => document.getElementById(id).value.trim();
  const numberOrNull = (id) => {
    const raw = value(id);
    return raw === '' ? null : Number(raw);
  };
  const textOrNull = (id) => value(id) === '' ? null : value(id);
  return {
    title: value('f-title'),
    author: textOrNull('f-author'),
    publisher: textOrNull('f-publisher'),
    publish_year: numberOrNull('f-year'),
    page_count: numberOrNull('f-pages'),
    illustrator: textOrNull('f-illust'),
    isbn: textOrNull('f-isbn'),
    status: value('f-status'),
    category_prefix: textOrNull('f-category'),
    location_code: textOrNull('f-loc'),
    legacy_id: numberOrNull('f-legacy'),
    note: textOrNull('f-note'),
    publish_date_raw: numberOrNull('f-year') === null ? null : String(numberOrNull('f-year')),
  };
}

function memberPayloadFromForm() {
  const value = (id) => document.getElementById(id).value.trim();
  const textOrNull = (id) => value(id) === '' ? null : value(id);
  return {
    card_number: textOrNull('m-card'),
    full_name: value('m-name'),
    email: textOrNull('m-email'),
    phone: textOrNull('m-phone'),
    address: textOrNull('m-address'),
    notes: textOrNull('m-notes'),
    is_active: document.getElementById('m-active').checked,
  };
}

/* -------------------------------------------------------------- circulation */

async function renderCirculation(host, keepScroll) {
  const scroll = keepScroll ? window.scrollY : 0;
  const tab = state.circulation.tab;

  // Az összesítő számokhoz mindig a teljes lista kell, a lapfülek számához
  // pedig a visszahozott kölcsönzések is.
  const [summary, returnedData, pickedBook, pickedMember] = await Promise.all([
    api('/loans'),
    api('/loans?state=returned'),
    resolvePickedBook(),
    resolvePickedMember(),
  ]);
  state.circulation.data = summary;

  const rows = tab === 'overdue'
    ? summary.overdue
    : tab === 'returned'
      ? (returnedData.returned || [])
      : summary.active;

  host.innerHTML = `
    <h2>${esc(t('circulation_title'))}</h2>

    <div class="grid two">
      <div class="card">
        <h3 style="margin-top:0">${esc(t('quick_issue'))}</h3>
        <div class="toolbar">
          <div class="field picker" style="flex:1 1 220px">
            <label>${esc(t('select_member'))}</label>
            ${pickedMember
              ? `<div><span class="badge">${esc(pickedMember.card_number)} — ${esc(pickedMember.full_name)}</span>
                   <button class="btn tiny" data-action="pick-clear" data-kind="member">${esc(t('reset'))}</button></div>`
              : `<input id="pick-member-q" type="search" autocomplete="off" placeholder="${esc(t('search_member_placeholder'))}">
                 <div id="pick-member-results" hidden></div>`}
          </div>
          <div class="field picker" style="flex:1 1 220px">
            <label>${esc(t('select_book'))}</label>
            ${pickedBook
              ? `<div><span class="badge">${esc(pickedBook.location_code || '—')} — ${esc(pickedBook.title)}</span>
                   <button class="btn tiny" data-action="pick-clear" data-kind="book">${esc(t('reset'))}</button></div>`
              : `<input id="pick-book-q" type="search" autocomplete="off" placeholder="${esc(t('search_placeholder'))}">
                 <div id="pick-book-results" hidden></div>`}
          </div>
        </div>
        <div class="toolbar">
          <div class="field" style="width:120px">
            <label>${esc(t('loan_days'))}</label>
            <input id="issue-days" type="number" min="1" max="365" value="${state.settings ? state.settings.loan_period_days : 30}">
          </div>
          <button class="btn primary" data-action="loan-issue" ${pickedBook && pickedMember ? '' : 'disabled'}>${esc(t('borrow'))}</button>
        </div>
      </div>

      <div class="card">
        <h3 style="margin-top:0">${esc(t('statistics'))}</h3>
        <div class="grid stats" style="grid-template-columns:repeat(auto-fill,minmax(150px,1fr))">
          <div class="card" style="box-shadow:none"><div class="label">${esc(t('active_loans'))}</div><div class="value">${summary.active.length}</div></div>
          <div class="card" style="box-shadow:none"><div class="label">${esc(t('overdue_loans'))}</div><div class="value ${summary.overdue.length ? 'danger' : ''}">${summary.overdue.length}</div></div>
          <div class="card" style="box-shadow:none"><div class="label">${esc(t('total'))}</div><div class="value">${summary.active.length + summary.overdue.length}</div></div>
        </div>
      </div>
    </div>

    <div class="toolbar" style="margin-top:20px">
      <button class="btn ${tab === 'active' ? 'primary' : ''}" data-action="circ-tab" data-tab="active">${esc(t('active_loans'))} (${summary.active.length})</button>
      <button class="btn ${tab === 'overdue' ? 'primary' : ''}" data-action="circ-tab" data-tab="overdue">${esc(t('overdue_loans'))} (${summary.overdue.length})</button>
      <button class="btn ${tab === 'returned' ? 'primary' : ''}" data-action="circ-tab" data-tab="returned">${esc(t('history'))} (${(returnedData.returned || []).length})</button>
    </div>

    <div id="circ-table" class="card" style="padding:0;overflow:auto">
      ${loansTable(rows, tab)}
    </div>`;

  if (keepScroll) window.scrollTo(0, scroll);
}

// A kiválasztott könyv/olvasó feloldása (a lista újratöltése után is megmarad).
async function resolvePickedBook() {
  const pick = state.circulation.pick.book;
  if (!pick) return null;
  if (pick.title !== undefined) return pick;
  try {
    const found = await api(`/books/${pick.id}`);
    const book = found && found.book ? found.book : found;
    state.circulation.pick.book = book;
    return book;
  } catch (_) {
    state.circulation.pick.book = null;
    return null;
  }
}

async function resolvePickedMember() {
  const pick = state.circulation.pick.member;
  if (!pick) return null;
  if (pick.full_name !== undefined) return pick;
  try {
    const found = await api(`/members/${pick.id}`);
    state.circulation.pick.member = found;
    return found;
  } catch (_) {
    state.circulation.pick.member = null;
    return null;
  }
}

// Kiválasztott könyv/olvasó keresőpaneljének megjelenítése.
async function renderPicker(kind) {
  const q = (document.getElementById(`pick-${kind}-q`) || {}).value || '';
  const box = document.getElementById(`pick-${kind}-results`);
  if (!box) return;

  if (q.trim().length < 2) {
    box.hidden = true;
    box.innerHTML = '';
    return;
  }

  const path = kind === 'book'
    ? `/books?q=${encodeURIComponent(q)}&per_page=20&sort_by=location_code`
    : `/members/search?q=${encodeURIComponent(q)}&limit=20`;
  const data = await api(path);
  const items = data.items || [];

  box.innerHTML = items.length
    ? items.map((item) => kind === 'book'
      ? `<button type="button" class="picker-item" data-action="pick-book" data-id="${item.book.id}">
           <span class="mono">${esc(item.book.location_code || '—')}</span> — ${esc(item.book.title)}
           ${item.book.author ? `<br><span class="hint">${esc(item.book.author)}</span>` : ''}
         </button>`
      : `<button type="button" class="picker-item" data-action="pick-member" data-id="${item.id}">
           <span class="mono">${esc(item.card_number)}</span> — ${esc(item.full_name)}
           ${item.is_active ? '' : `<br><span class="hint">${esc(t('inactive'))}</span>`}
         </button>`).join('')
    : `<p class="hint picker-empty">${esc(t('no_results'))}</p>`;
  box.hidden = false;
}

function closePickers() {
  ['book', 'member'].forEach((kind) => {
    const box = document.getElementById(`pick-${kind}-results`);
    if (box) box.hidden = true;
  });
}

function loansTable(rows, tab) {
  const list = rows || [];
  if (!list.length) {
    const key = tab === 'returned' ? 'no_history' : 'no_active_loans';
    return `<p class="hint" style="padding:14px">${esc(t(key))}</p>`;
  }
  const today = state.circulation.data ? state.circulation.data.today : null;
  return `<table>
    <thead><tr>
      <th>${esc(t('location_code'))}</th>
      <th>${esc(t('title'))}</th>
      <th>${esc(t('member'))}</th>
      <th>${esc(t('borrowed_at'))}</th>
      <th>${esc(t('due_date'))}</th>
      <th>${esc(t('status'))}</th>
      <th>${esc(t('actions'))}</th>
    </tr></thead>
    <tbody>
      ${list.map((loan) => {
        const returned = tab === 'returned' || !!loan.returned_at;
        const overdue = !returned && overdueDays(loan, today) > 0;
        const badge = returned ? 'returned' : overdue ? 'overdue' : 'borrowed';
        const badgeKey = returned ? 'loan_returned_status' : overdue ? 'loan_overdue' : 'loan_active';
        const days = overdue ? overdueDays(loan, today) : 0;
        return `<tr>
          <td class="mono">${dash(loan.location_code)}</td>
          <td>${dash(loan.book_title)}<br><span class="hint">${dash(loan.book_author)}</span></td>
          <td>${dash(loan.member_name)}<br><span class="hint">${dash(loan.member_card)}</span></td>
          <td>${esc((loan.borrowed_at || '').slice(0, 10))}</td>
          <td>${esc((loan.due_date || '').slice(0, 10))}</td>
          <td><span class="badge ${badge}">${esc(t(badgeKey))}</span>${overdue ? `<br><span class="hint">${esc(t('overdue_days'))}: ${days}</span>` : ''}</td>
          <td style="white-space:nowrap">
            ${returned
              ? `<span class="hint">${esc((loan.returned_at || '').slice(0, 10))}</span>`
              : `<button class="btn tiny primary" data-action="loan-return" data-id="${loan.id}">${esc(t('return_book'))}</button>
                 <button class="btn tiny" data-action="loan-extend" data-id="${loan.id}" data-days="14">+14</button>
                 <button class="btn tiny" data-action="loan-extend" data-id="${loan.id}" data-days="30">+30</button>`}
          </td>
        </tr>`;
      }).join('')}
    </tbody>
  </table>`;
}

function overdueDays(loan, today) {
  if (!loan.due_date || !today) return 0;
  const due = Date.parse(loan.due_date.slice(0, 10) + 'T00:00:00Z');
  const now = Date.parse(today.slice(0, 10) + 'T00:00:00Z');
  if (Number.isNaN(due) || Number.isNaN(now) || due >= now) return 0;
  return Math.round((now - due) / 86400000);
}

/* ------------------------------------------------------------------ members */

async function renderMembers(host, keepScroll) {
  const scroll = keepScroll ? window.scrollY : 0;
  const params = new URLSearchParams({ q: state.members.q, page: state.members.page, per_page: 25 });
  const data = await api(`/members?${params}`);
  state.members.total = data.total;

  host.innerHTML = `
    <h2>${esc(t('members_title'))}</h2>
    <div class="toolbar">
      <div class="field" style="flex:1 1 260px">
        <label>${esc(t('search'))}</label>
        <input id="member-q" type="search" value="${esc(state.members.q)}" placeholder="${esc(t('search_member_placeholder'))}">
      </div>
      <button class="btn primary" data-action="member-search">${esc(t('search'))}</button>
      <button class="btn" data-action="member-new">+ ${esc(t('new_member'))}</button>
      <button class="btn" data-action="export" data-format="members">${esc(t('export_members'))}</button>
    </div>

    <div class="card" style="padding:0;overflow:auto">
      <table>
        <thead><tr>
          <th>${esc(t('card_number'))}</th>
          <th>${esc(t('full_name'))}</th>
          <th>${esc(t('email'))}</th>
          <th>${esc(t('phone'))}</th>
          <th>${esc(t('is_active'))}</th>
          <th>${esc(t('actions'))}</th>
        </tr></thead>
        <tbody>
          ${data.items.map((m) => `
            <tr>
              <td class="mono">${esc(m.card_number)}</td>
              <td>${dash(m.full_name)}</td>
              <td>${dash(m.email)}</td>
              <td>${dash(m.phone)}</td>
              <td><span class="badge ${m.is_active ? 'available' : 'archived'}">${esc(t(m.is_active ? 'active' : 'inactive'))}</span></td>
              <td style="white-space:nowrap">
                <button class="btn tiny" data-action="member-detail" data-id="${m.id}">${esc(t('member_details'))}</button>
                <button class="btn tiny" data-action="member-edit" data-id="${m.id}">${esc(t('edit'))}</button>
                <button class="btn tiny" data-action="member-toggle" data-id="${m.id}" data-active="${m.is_active ? 1 : 0}">${esc(t(m.is_active ? 'deactivate' : 'activate'))}</button>
                <button class="btn tiny danger" data-action="member-delete" data-id="${m.id}">${esc(t('delete'))}</button>
              </td>
            </tr>`).join('') || `<tr><td colspan="6"><p class="hint">${esc(t('no_results'))}</p></td></tr>`}
        </tbody>
      </table>
    </div>

    <div class="pager">
      <button class="btn" data-action="member-page" data-page="${state.members.page - 1}" ${state.members.page <= 1 ? 'disabled' : ''}>${esc(t('previous'))}</button>
      <span>${esc(t('page'))} ${state.members.page} / ${Math.max(1, data.total_pages)}</span>
      <span class="spacer"></span>
      <span class="hint">${esc(t('total'))}: ${data.total}</span>
      <button class="btn" data-action="member-page" data-page="${state.members.page + 1}" ${state.members.page >= data.total_pages ? 'disabled' : ''}>${esc(t('next'))}</button>
    </div>`;

  if (keepScroll) window.scrollTo(0, scroll);
}

async function memberFormDialog(member) {
  const isNew = !member;
  const m = member || {};
  openDialog(isNew ? t('new_member') : t('edit_member'), `
    <div class="field"><label>${esc(t('card_number'))}</label><input id="m-card" value="${esc(m.card_number || '')}" placeholder="${esc(t('generate_card'))}"></div>
    <div class="field"><label>${esc(t('full_name'))}</label><input id="m-name" value="${esc(m.full_name || '')}"></div>
    <div class="field"><label>${esc(t('email'))}</label><input id="m-email" value="${esc(m.email || '')}"></div>
    <div class="field"><label>${esc(t('phone'))}</label><input id="m-phone" value="${esc(m.phone || '')}"></div>
    <div class="field full"><label>${esc(t('address'))}</label><input id="m-address" value="${esc(m.address || '')}"></div>
    <div class="field full"><label>${esc(t('notes'))}</label><textarea id="m-notes" rows="2">${esc(m.notes || '')}</textarea></div>
    <div class="field"><label><input id="m-active" type="checkbox" ${m.is_active === 0 ? '' : 'checked'}> ${esc(t('is_active'))}</label></div>
  `, `
    <button class="btn" data-action="dialog-close">${esc(t('cancel'))}</button>
    <button class="btn primary" data-action="member-save" data-id="${m.id || ''}">${esc(t('save'))}</button>
  `);
}

async function memberDetailDialog(id) {
  const detail = await api(`/members/${id}`);
  const m = detail.member || detail;
  const loanRows = (rows, withStatus) => rows.length ? `
    <table>
      <thead><tr><th>${esc(t('location_code'))}</th><th>${esc(t('title'))}</th><th>${esc(t('due_date'))}</th>${withStatus ? `<th>${esc(t('status'))}</th>` : ''}</tr></thead>
      <tbody>${rows.map((l) => `
        <tr>
          <td class="mono">${dash(l.location_code)}</td>
          <td>${dash(l.book_title)}</td>
          <td>${esc((l.due_date || '').slice(0, 10))}</td>
          ${withStatus ? `<td>${esc((l.returned_at || '').slice(0, 10))}</td>` : ''}
        </tr>`).join('')}</tbody>
    </table>` : `<p class="hint">${esc(t('no_results'))}</p>`;

  const titleName = (m.full_name || '').trim() || m.card_number;
  openDialog(`${t('member_details')} — ${titleName}`, `
    <div class="card full" style="box-shadow:none">
      <div class="grid stats" style="grid-template-columns:repeat(auto-fill,minmax(140px,1fr))">
        <div><div class="label">${esc(t('card_number'))}</div><div class="mono">${esc(m.card_number)}</div></div>
        <div><div class="label">${esc(t('email'))}</div><div>${dash(m.email)}</div></div>
        <div><div class="label">${esc(t('phone'))}</div><div>${dash(m.phone)}</div></div>
        <div><div class="label">${esc(t('member_since'))}</div><div>${esc((m.created_at || '').slice(0, 10))}</div></div>
        <div><div class="label">${esc(t('total_loans'))}</div><div>${detail.total_loans}</div></div>
        <div><div class="label">${esc(t('active_loans'))}</div><div>${detail.active_loans.length}</div></div>
      </div>
    </div>
    <div class="full"><h3>${esc(t('active_loans'))}</h3>${loanRows(detail.active_loans, false)}</div>
    <div class="full"><h3>${esc(t('history'))}</h3>${loanRows(detail.history, true)}</div>
  `, `<button class="btn" data-action="dialog-close">${esc(t('close'))}</button>`);
}

/* ------------------------------------------------------------------ reports */

async function renderReports(host) {
  await ensureCategories();
  const [topBooks, topMembers] = await Promise.all([
    api('/reports/top-books?limit=20'),
    api('/reports/top-members?limit=20'),
  ]);

  host.innerHTML = `
    <h2>${esc(t('reports_title'))}</h2>

    <div class="toolbar">
      <div class="field"><label>${esc(t('category'))}</label>
        <select id="inv-category"><option value="">${esc(t('all'))}</option>${categoryOptions('')}</select>
      </div>
      <button class="btn" data-action="inventory-run">${esc(t('inventory_by_category'))}</button>
      <button class="btn" data-action="export" data-format="inventory">${esc(t('inventory_sheet'))} CSV</button>
    </div>

    <div id="inventory-host"></div>

    <div class="grid two" style="margin-top:22px">
      <div>
        <h3>${esc(t('top_books'))}</h3>
        <div class="card" style="padding:0">
          <table>
            <thead><tr><th>${esc(t('title'))}</th><th>${esc(t('location_code'))}</th><th class="num">${esc(t('loan_count'))}</th></tr></thead>
            <tbody>${topBooks.items.map((r) => `
              <tr><td>${dash(r.title)}<br><span class="hint">${dash(r.author)}</span></td><td class="mono">${dash(r.location_code)}</td><td class="num">${r.loan_count}</td></tr>
            `).join('') || `<tr><td colspan="3"><p class="hint">${esc(t('no_results'))}</p></td></tr>`}</tbody>
          </table>
        </div>
      </div>
      <div>
        <h3>${esc(t('top_members'))}</h3>
        <div class="card" style="padding:0">
          <table>
            <thead><tr><th>${esc(t('full_name'))}</th><th>${esc(t('card_number'))}</th><th class="num">${esc(t('loan_count'))}</th><th class="num">${esc(t('active_count'))}</th></tr></thead>
            <tbody>${topMembers.items.map((r) => `
              <tr><td>${dash(r.full_name)}</td><td class="mono">${dash(r.card_number)}</td><td class="num">${r.loan_count}</td><td class="num">${r.active_count}</td></tr>
            `).join('') || `<tr><td colspan="4"><p class="hint">${esc(t('no_results'))}</p></td></tr>`}</tbody>
          </table>
        </div>
      </div>
    </div>`;
}

async function renderInventory() {
  const category = document.getElementById('inv-category').value;
  const params = new URLSearchParams();
  if (category) params.set('category', category);
  const data = await api(`/inventory?${params}`);

  document.getElementById('inventory-host').innerHTML = `
    <div class="card" style="padding:0;overflow:auto">
      <div style="padding:12px 16px">
        <strong>${esc(t('inventory_sheet'))}</strong>
        <span class="hint"> — ${esc(t('generated_at'))}: ${esc(data.generated_at.slice(0, 19).replace('T', ' '))}</span>
        <button class="btn tiny" data-action="print" style="margin-left:10px">${esc(t('print'))}</button>
      </div>
      <table>
        <thead><tr>
          <th class="num">${esc(t('sheet_number'))}</th>
          <th>${esc(t('location_code'))}</th>
          <th>${esc(t('title'))}</th>
          <th>${esc(t('author'))}</th>
          <th class="num">${esc(t('publish_year'))}</th>
          <th>${esc(t('isbn'))}</th>
          <th>${esc(t('status'))}</th>
          <th>${esc(t('signature'))}</th>
        </tr></thead>
        <tbody>${data.items.map((b, i) => `
          <tr>
            <td class="num">${i + 1}</td>
            <td class="mono">${dash(b.location_code)}</td>
            <td>${dash(b.title)}</td>
            <td>${dash(b.author)}</td>
            <td class="num">${b.publish_year ?? '—'}</td>
            <td class="mono">${dash(b.isbn)}</td>
            <td>${esc(t(`status_${b.status}`))}</td>
            <td></td>
          </tr>`).join('') || `<tr><td colspan="8"><p class="hint">${esc(t('no_results'))}</p></td></tr>`}
        </tbody>
      </table>
    </div>`;
}

/* ------------------------------------------------------------------- import */

async function renderImport(host) {
  host.innerHTML = `
    <h2>${esc(t('import_title'))}</h2>

    <div class="grid two">
      <div class="card">
        <h3 style="margin-top:0">${esc(t('import'))}</h3>
        <div class="field"><label>${esc(t('import_file'))}</label><input id="csv-file" type="file" accept=".csv,.txt"></div>
        <div class="field"><label>${esc(t('dup_strategy'))}</label>
          <select id="csv-strategy">
            <option value="skip">${esc(t('strategy_skip'))}</option>
            <option value="overwrite">${esc(t('strategy_overwrite'))}</option>
          </select>
        </div>
        <div class="field"><label><input id="csv-auto" type="checkbox" checked> ${esc(t('unknown_category_added'))}</label></div>
        <div class="toolbar" style="margin-top:10px">
          <button class="btn" data-action="import-preview">${esc(t('dry_run'))}</button>
          <button class="btn primary" data-action="import-run">${esc(t('start_import'))}</button>
        </div>
        <p class="hint">${esc(t('csv_utf8_bom_note'))}</p>
      </div>

      <div class="card">
        <h3 style="margin-top:0">${esc(t('export'))}</h3>
        <div class="toolbar">
          <button class="btn" data-action="export" data-format="books">${esc(t('export_catalog'))}</button>
          <button class="btn" data-action="export" data-format="loans">${esc(t('export_loans'))}</button>
          <button class="btn" data-action="export" data-format="members">${esc(t('export_members'))}</button>
        </div>
        <p class="hint">${esc(t('csv_utf8_bom_note'))}</p>
      </div>
    </div>

    <div id="import-report" style="margin-top:22px"></div>`;
}

async function runImport(dryRun) {
  const input = document.getElementById('csv-file');
  if (!input.files || !input.files.length) {
    toast(t('missing_field') || t('err_missing_field'), true);
    return;
  }
  const form = new FormData();
  form.append('file', input.files[0]);
  form.append('strategy', document.getElementById('csv-strategy').value);
  form.append('auto_create_categories', document.getElementById('csv-auto').checked ? '1' : '0');
  form.append('dry_run', dryRun ? '1' : '0');

  const report = await apiForm(dryRun ? '/import/preview' : '/import/run', form);
  renderImportReport(report);
  toast(t(report.dry_run ? 'dry_run' : 'import_success'));
}

function renderImportReport(report) {
  const counters = [
    ['rows_read', report.rows_read],
    ['rows_imported', report.rows_imported],
    ['rows_updated', report.rows_updated],
    ['rows_skipped_empty', report.rows_skipped_empty],
    ['rows_duplicate', report.rows_duplicate],
    ['rows_failed', report.rows_failed],
    ['unknown_category_added', report.categories_created],
  ];

  document.getElementById('import-report').innerHTML = `
    <h3>${esc(t('import_summary'))} <span class="badge">${esc(report.filename)}</span>
      ${report.dry_run ? `<span class="badge borrowed">${esc(t('dry_run'))}</span>` : ''}
      <span class="badge">${esc(t(report.strategy.label_key))}</span>
    </h3>
    <div class="grid stats">
      ${counters.map(([key, value]) => `
        <div class="card">
          <div class="label">${esc(t(key))}</div>
          <div class="value ${key === 'rows_failed' && value > 0 ? 'danger' : key === 'rows_duplicate' && value > 0 ? 'warn' : ''}">${value}</div>
        </div>`).join('')}
    </div>

    ${report.by_category.length ? `
      <h3>${esc(t('category_distribution'))}</h3>
      <div class="card"><div class="bars">
        ${report.by_category.map((c) => {
          const max = Math.max(...report.by_category.map((x) => x.count));
          return `<div class="bar-row">
            <div class="name">${esc(c.prefix)}</div>
            <div class="bar"><span style="width:${Math.round((c.count / max) * 100)}%"></span></div>
            <div class="count">${c.count}</div>
          </div>`;
        }).join('')}
      </div></div>` : ''}

    <h3>${esc(t('problem_rows'))} (${report.problems.length}${report.problems_truncated ? '+' : ''})</h3>
    <div class="card problem-table" style="padding:0;overflow:auto;max-height:420px">
      <table>
        <thead><tr>
          <th class="num">${esc(t('row_number'))}</th>
          <th>${esc(t('reason'))}</th>
          <th>${esc(t('title'))}</th>
          <th>${esc(t('location_code'))}</th>
          <th>${esc(t('note'))}</th>
        </tr></thead>
        <tbody>
          ${report.problems.map((p) => `
            <tr>
              <td class="num">${p.row_number || ''}</td>
              <td>${esc(t(p.message_key))} <span class="hint">${esc(p.kind)}</span></td>
              <td>${dash(p.title)}</td>
              <td class="mono">${dash(p.location_code)}</td>
              <td class="hint">${esc(p.detail)}</td>
            </tr>`).join('') || `<tr><td colspan="5"><p class="hint">${esc(t('no_warnings'))}</p></td></tr>`}
        </tbody>
      </table>
    </div>`;
}

/* ----------------------------------------------------------------- settings */

async function renderSettings(host) {
  const s = await api('/settings');
  state.settings = s;

  host.innerHTML = `
    <h2>${esc(t('settings_title'))}</h2>
    <div class="grid two">
      <div class="card">
        <div class="field"><label>${esc(t('library_name'))}</label><input id="s-name" value="${esc(s.library_name)}"></div>
        <div class="field"><label>${esc(t('loan_period_days'))}</label><input id="s-loan" type="number" min="1" max="365" value="${s.loan_period_days}"></div>
        <div class="field"><label>${esc(t('max_loans_per_member'))}</label><input id="s-max" type="number" min="1" max="100" value="${s.max_loans_per_member}"></div>
        <div class="field"><label>${esc(t('extension_days'))}</label><input id="s-ext" type="number" min="1" max="365" value="${s.extension_days}"></div>
        <div class="field"><label>${esc(t('due_soon_days'))}</label><input id="s-due" type="number" min="1" max="60" value="${s.due_soon_days}"></div>
        <div class="field"><label>${esc(t('default_language'))}</label>
          <select id="s-lang">${LANGS.map((l) => `<option value="${l.code}" ${l.code === s.default_language ? 'selected' : ''}>${esc(l.name)}</option>`).join('')}</select>
        </div>
        <div class="field"><label>${esc(t('currency'))}</label><input id="s-currency" value="${esc(s.currency)}"></div>
        <div class="toolbar" style="margin-top:12px">
          <button class="btn primary" data-action="settings-save">${esc(t('save'))}</button>
        </div>
      </div>

      <div class="card">
        <h3 style="margin-top:0">${esc(t('system_info'))}</h3>
        <p><span class="label">${esc(t('backup_db'))}</span></p>
        <div class="toolbar">
          <button class="btn" data-action="export" data-format="books">${esc(t('download_backup'))}</button>
        </div>
        <p class="hint">${esc(t('csv_utf8_bom_note'))}</p>
        <p class="hint">${esc(t('version'))}: <span class="mono">0.1.0</span></p>
      </div>
    </div>`;
}

/* -------------------------------------------------------------------- events */

document.addEventListener('click', (event) => {
  const langButton = event.target.closest('[data-lang]');
  if (langButton) {
    guard(async () => {
      await loadDictionary(langButton.dataset.lang);
      await show(state.view);
    });
    return;
  }

  const tab = event.target.closest('#tabs .tab');
  if (tab) { guard(() => show(tab.dataset.view)); return; }

  const btn = event.target.closest('[data-action]');
  if (!btn) return;

  const action = btn.dataset.action;
  const id = btn.dataset.id ? Number(btn.dataset.id) : null;

  guard(async () => {
    switch (action) {
      case 'dialog-close': closeDialog(); break;

      case 'catalog-search': readCatalogFilter(); state.catalog.page = 1; await renderCatalog(document.getElementById('view'), true); break;
      case 'catalog-reset':
        state.catalog.filter = { q: '', category: '', status: '', year_from: '', year_to: '', sort_by: 'location_code', sort_dir: 'asc' };
        state.catalog.page = 1;
        await renderCatalog(document.getElementById('view'), true);
        break;
      case 'catalog-page': {
        const page = Number(btn.dataset.page);
        if (page >= 1 && page <= Math.max(1, state.catalog.totalPages)) { state.catalog.page = page; await renderCatalog(document.getElementById('view'), true); }
        break;
      }

      case 'book-new': await bookFormDialog(null); break;
      case 'book-edit': {
        const data = await api(`/books/${id}`);
        await bookFormDialog(data.book);
        break;
      }
      case 'book-save': {
        const payload = bookPayloadFromForm();
        if (id) await api(`/books/${id}`, { method: 'PUT', body: payload });
        else await api('/books', { method: 'POST', body: payload });
        closeDialog();
        toast(t('success_saved'));
        await renderCatalog(document.getElementById('view'), true);
        break;
      }
      case 'book-dup': {
        const created = await api(`/books/${id}/duplicate`, { method: 'POST', body: {} });
        toast(`${t('duplicate_book')}: ${created.book.location_code || created.id}`);
        await renderCatalog(document.getElementById('view'), true);
        break;
      }
      case 'book-delete':
        if (window.confirm(deleteBookConfirm(id))) {
          await api(`/books/${id}`, { method: 'DELETE' });
          closeDialog();
          toast(t('success_deleted'));
          if (state.view === 'circulation') await renderCirculation(document.getElementById('view'), true);
          else await renderCatalog(document.getElementById('view'), true);
        }
        break;
      case 'book-status': {
        const next = window.prompt(`${t('status')}: available / borrowed / damaged / lost / archived`, 'available');
        if (!next) break;
        await api(`/books/${id}/status`, { method: 'PUT', body: { status: next.trim() } });
        toast(t('success_saved'));
        await renderCatalog(document.getElementById('view'), true);
        break;
      }
      case 'book-label': {
        const label = await api(`/books/${id}/label`);
        window.open(`/api/export/inventory?category=${encodeURIComponent(label.category_prefix || '')}`, '_blank');
        break;
      }
      case 'suggest-location': {
        const prefix = document.getElementById('f-category').value;
        if (!prefix) throw new Error(t('select_category'));
        const suggestion = await api(`/categories/${encodeURIComponent(prefix)}/next-location`);
        document.getElementById('f-loc').value = suggestion.suggested_location;
        break;
      }

      case 'circ-tab':
        state.circulation.tab = btn.dataset.tab;
        await renderCirculation(document.getElementById('view'), true);
        break;
      case 'pick-book':
        state.circulation.pick.book = { id };
        await renderCirculation(document.getElementById('view'), true);
        break;
      case 'pick-member':
        state.circulation.pick.member = { id };
        await renderCirculation(document.getElementById('view'), true);
        break;
      case 'pick-clear':
        state.circulation.pick[btn.dataset.kind] = null;
        await renderCirculation(document.getElementById('view'), true);
        break;
      case 'loan-issue': {
        const memberId = state.circulation.pick.member ? state.circulation.pick.member.id : 0;
        const bookId = state.circulation.pick.book ? state.circulation.pick.book.id : 0;
        if (!memberId) throw new Error(t('select_member'));
        if (!bookId) throw new Error(t('select_book'));
        const days = Number(document.getElementById('issue-days').value) || null;
        await api('/loans', { method: 'POST', body: { book_id: bookId, member_id: memberId, loan_days: days } });
        toast(t('loan_created'));
        state.circulation.pick = { book: null, member: null };
        await renderCirculation(document.getElementById('view'), true);
        break;
      }
      case 'loan-return':
        await api(`/loans/${id}/return`, { method: 'POST', body: {} });
        toast(t('loan_returned'));
        await renderCirculation(document.getElementById('view'), true);
        break;
      case 'loan-extend':
        await api(`/loans/${id}/extend`, { method: 'POST', body: { days: Number(btn.dataset.days) } });
        toast(t('loan_extended'));
        await renderCirculation(document.getElementById('view'), true);
        break;

      case 'member-search':
        state.members.q = document.getElementById('member-q').value.trim();
        state.members.page = 1;
        await renderMembers(document.getElementById('view'), true);
        break;
      case 'member-page': {
        const page = Number(btn.dataset.page);
        if (page >= 1) { state.members.page = page; await renderMembers(document.getElementById('view'), true); }
        break;
      }
      case 'member-new': await memberFormDialog(null); break;
      case 'member-edit': {
        const detail = await api(`/members/${id}`);
        await memberFormDialog(detail.member || detail);
        break;
      }
      case 'member-save': {
        const payload = memberPayloadFromForm();
        if (id) await api(`/members/${id}`, { method: 'PUT', body: payload });
        else await api('/members', { method: 'POST', body: payload });
        closeDialog();
        toast(t('success_saved'));
        await renderMembers(document.getElementById('view'), true);
        break;
      }
      case 'member-detail': await memberDetailDialog(id); break;
      case 'member-toggle':
        await api(`/members/${id}/active`, { method: 'PUT', body: { is_active: btn.dataset.active !== '1' } });
        toast(t('success_saved'));
        await renderMembers(document.getElementById('view'), true);
        break;
      case 'member-delete':
        if (window.confirm(t('confirm_delete_member'))) {
          await api(`/members/${id}`, { method: 'DELETE' });
          toast(t('success_deleted'));
          await renderMembers(document.getElementById('view'), true);
        }
        break;

      case 'inventory-run': await renderInventory(); break;
      case 'print': window.print(); break;

      case 'import-preview': await runImport(true); break;
      case 'import-run': await runImport(false); break;

      case 'export': {
        const format = btn.dataset.format || 'books';
        const params = new URLSearchParams({ format });
        if (format === 'books' && state.view === 'catalog') {
          Object.entries(state.catalog.filter).forEach(([k, v]) => { if (v) params.set(k, v); });
        }
        if (format === 'inventory') {
          const select = document.getElementById('inv-category');
          if (select && select.value) params.set('category', select.value);
        }
        window.location.href = `${API}/export/${format === 'inventory' ? 'inventory' : format}?${params}`;
        break;
      }

      case 'settings-save': {
        const payload = {
          library_name: document.getElementById('s-name').value.trim(),
          loan_period_days: Number(document.getElementById('s-loan').value),
          max_loans_per_member: Number(document.getElementById('s-max').value),
          extension_days: Number(document.getElementById('s-ext').value),
          due_soon_days: Number(document.getElementById('s-due').value),
          default_language: document.getElementById('s-lang').value,
          currency: document.getElementById('s-currency').value.trim(),
        };
        state.settings = await api('/settings', { method: 'PUT', body: payload });
        toast(t('settings_saved'));
        break;
      }
      default: break;
    }
  });
});

let pickerTimer = null;

document.addEventListener('input', (event) => {
  const target = event.target;
  if (!target || !target.id) return;
  const match = /^pick-(book|member)-q$/.exec(target.id);
  if (!match) return;
  const kind = match[1];
  clearTimeout(pickerTimer);
  pickerTimer = setTimeout(() => {
    guard(() => renderPicker(kind));
  }, 220);
});

document.addEventListener('click', (event) => {
  if (event.target.closest('.picker')) return;
  closePickers();
});

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') { closePickers(); return; }
  const pick = event.target.id ? /^pick-(book|member)-q$/.exec(event.target.id) : null;
  if (event.key === 'Enter' && pick) {
    event.preventDefault();
    const box = document.getElementById(`pick-${pick[1]}-results`);
    const first = box && box.querySelector('[data-action]');
    if (first) first.click();
    return;
  }
  if (event.key === 'Enter' && event.target.id === 'member-q') {
    event.preventDefault();
    document.querySelector('[data-action="member-search"]').click();
  }
  if (event.key === 'Enter' && event.target.closest('#catalog-filter')) {
    event.preventDefault();
    document.querySelector('[data-action="catalog-search"]').click();
  }
});

/* --------------------------------------------------------------------- start */

const VIEW_NAMES = ['dashboard', 'catalog', 'circulation', 'members', 'reports', 'import', 'settings'];

// A tálcaikon "Beállítások" művelete a `/#settings` címre nyitja a felületet.
function viewFromLocation() {
  const hash = (window.location.hash || '').replace(/^#\/?/, '').trim();
  return VIEW_NAMES.includes(hash) ? hash : null;
}

document.addEventListener('hashchange', () => {
  const view = viewFromLocation();
  if (view && view !== state.view) guard(() => show(view));
});

(async function start() {
  await guard(async () => {
    await loadDictionary(initialLanguage());
    try {
      state.settings = await api('/settings');
    } catch (_) { /* alapértékek maradnak */ }
    await show(viewFromLocation() || 'dashboard');
  });
})();
