/* Prometheus Könyvtár – nézetek, 1. rész: irányítópult és katalógus. */
'use strict';

const VIEWS = {};

/* ================================================================ irányítópult */

VIEWS.dashboard = {
  icon: 'dashboard',
  title: 'nav_dashboard',
  async render(root) {
    root.innerHTML = skeleton(6);
    const [data, readyRes] = await Promise.all([
      api('/dashboard'),
      api('/reservations?state=ready').catch(() => ({ items: [] })),
    ]);
    const ready = readyRes.items;
    const readyById = new Map(ready.map((r) => [String(r.id), r]));
    const s = data.stats;
    state.counts.overdue = s.overdue_loans;
    updateNavBadges();

    const kpi = (cls, ico, num, key, go) => `
      <a class="card kpi ${cls}" data-go="${go}">
        <span class="badge-ico">${icon(ico)}</span>
        <span><span class="num">${num}</span><br><span class="lbl">${esc(t(key))}</span></span></a>`;

    const warnList = (items, emptyKey) => items.length
      ? `<ul class="list">${items.map((w) => `
          <li class="clickable" data-open-loan-member="${w.member_id}">
            <div class="grow"><div><b>${esc(w.title)}</b></div>
              <div class="muted">${esc(w.member_name)} · <span class="mono">${esc(w.card_number)}</span>${w.location_code ? ' · ' + esc(w.location_code) : ''}</div></div>
            ${dueBadge(w.days_left)}
            <button type="button" class="btn btn-sm" data-return="${w.loan_id}" title="${esc(t('return_book'))}">${icon('undo')}</button>
          </li>`).join('')}</ul>`
      : emptyState(t(emptyKey), 'check');

    const maxTotal = Math.max(1, ...data.by_category.map((c) => c.total));
    const breakdown = data.by_category.length
      ? data.by_category.map((c) => `
          <div class="bar-row" data-cat="${esc(c.prefix)}" style="cursor:pointer">
            <span title="${esc(nameOf(c))}"><span class="tag">${esc(c.prefix)}</span> ${esc(nameOf(c))}</span>
            <div class="bar" title="${c.borrowed} / ${c.total}">
              <i style="width:${((c.total - c.borrowed) / maxTotal) * 100}%"></i><i class="b" style="width:${(c.borrowed / maxTotal) * 100}%"></i></div>
            <span class="num mono">${c.total}</span></div>`).join('')
      : emptyState(t('no_results'));

    const readyCard = ready.length ? `
      <section class="card" style="margin-bottom:16px;border-color:var(--info)">
        <div class="card-head"><h2>${icon('book')} ${esc(t('ready_reservations'))} <span class="badge info">${ready.length}</span></h2></div>
        <ul class="list">${ready.map((r) => `
          <li><div class="grow"><div><b>${esc(r.book_title)}</b> <span class="mono muted">${esc(r.location_code || '')}</span></div>
            <div class="muted">${esc(t('held_for'))}: <b>${esc(r.member_name)}</b>${r.member_phone ? ' · ' + esc(r.member_phone) : ''}</div></div>
            ${reservationBadge(r)}
            <button type="button" class="btn btn-sm btn-primary" data-res-lend="${r.id}">${icon('circulation')} ${esc(t('borrow'))}</button>
            <button type="button" class="btn btn-sm btn-icon" data-res-cancel="${r.id}" aria-label="${esc(t('cancel_reservation'))}">${icon('close')}</button></li>`).join('')}</ul>
      </section>` : '';

    root.innerHTML = `
      <div class="grid kpis">
        ${kpi('', 'book', s.total_books, 'stat_total_books', 'catalog:')}
        ${kpi('ok', 'check', s.available_books, 'stat_available', 'catalog:available')}
        ${kpi('warn', 'circulation', s.borrowed_books, 'stat_borrowed', 'catalog:borrowed')}
        ${kpi('danger', 'alert', s.overdue_loans, 'stat_overdue', 'circulation:overdue')}
        ${kpi('warn', 'clock', s.due_soon_loans, 'stat_due_soon', 'circulation:active')}
        ${kpi('', 'members', `${s.active_members}<small class="muted" style="font-size:.9rem;font-weight:500"> / ${s.total_members}</small>`, 'stat_members', 'members:')}
      </div>
      ${readyCard}
      <div class="grid cols-2">
        <section class="card"><div class="card-head"><h2>${icon('alert')} ${esc(t('warnings_overdue'))}</h2></div>${warnList(data.overdue, 'no_warnings')}</section>
        <section class="card"><div class="card-head"><h2>${icon('clock')} ${esc(t('warnings_due_soon'))}</h2></div>${warnList(data.due_soon, 'no_warnings')}</section>
      </div>
      <section class="card" style="margin-top:16px">
        <div class="card-head"><h2>${icon('folder')} ${esc(t('breakdown_by_category'))}</h2>
          <span class="stat-line"><span class="badge danger">${esc(t('stat_damaged'))}: ${s.damaged_books}</span>
          <span class="badge danger">${esc(t('stat_lost'))}: ${s.lost_books}</span>
          <span class="badge">${esc(t('stat_archived'))}: ${s.archived_books}</span></span></div>
        <div style="padding:8px 0">${breakdown}</div>
      </section>`;

    root.onclick = async (e) => {
      const ret = e.target.closest('[data-return]');
      if (ret) {
        e.stopPropagation();
        if (await returnLoan(ret.dataset.return)) VIEWS.dashboard.render(root);
        return;
      }
      const resLend = e.target.closest('[data-res-lend]');
      if (resLend) { if (await lendReservation(readyById.get(resLend.dataset.resLend))) VIEWS.dashboard.render(root); return; }
      const resCancel = e.target.closest('[data-res-cancel]');
      if (resCancel) { if (await cancelReservation(resCancel.dataset.resCancel)) VIEWS.dashboard.render(root); return; }
      const go = e.target.closest('[data-go]');
      if (go) {
        const [view, arg] = go.dataset.go.split(':');
        if (view === 'catalog') { resetCatalogFilter(); cat.f.status = arg || ''; }
        if (view === 'circulation') circ.tab = arg;
        navigate(view);
        return;
      }
      const row = e.target.closest('[data-cat]');
      if (row) { resetCatalogFilter(); cat.f.category = row.dataset.cat; navigate('catalog'); return; }
      const member = e.target.closest('[data-open-loan-member]');
      if (member) openMemberDrawer(Number(member.dataset.openLoanMember));
    };
  },
};

/* ================================================================== katalógus */

const cat = {
  f: { q: '', category: '', status: '', year_from: '', year_to: '', location_from: '', location_to: '', sort_by: 'location_code', sort_dir: 'asc' },
  page: 1,
  perPage: 25,
  selected: new Set(),
  advancedOpen: false,
  items: [],
};

function resetCatalogFilter() {
  Object.assign(cat.f, { q: '', category: '', status: '', year_from: '', year_to: '', location_from: '', location_to: '', sort_by: 'location_code', sort_dir: 'asc' });
  cat.page = 1;
  cat.selected.clear();
}

const STATUSES = ['available', 'borrowed', 'damaged', 'lost', 'archived'];
const SORT_COLUMNS = [
  ['location_code', 'location_code'], ['title', 'title'], ['category', null],
  ['publish_year', 'publish_year'], ['status', 'status'],
];

VIEWS.catalog = {
  icon: 'catalog',
  title: 'nav_catalog',
  async render(root) {
    const f = cat.f;
    root.innerHTML = `
      <div class="toolbar">
        <div class="grow">${icon('search')}<input id="cat-q" type="search" autocomplete="off" value="${esc(f.q)}" placeholder="${esc(t('search_placeholder'))}" aria-label="${esc(t('search'))}"></div>
        <select id="cat-category" aria-label="${esc(t('category'))}"><option value="">${esc(t('category'))}: ${esc(t('all'))}</option>
          ${state.categories.map((c) => `<option value="${esc(c.prefix)}"${c.prefix === f.category ? ' selected' : ''}>${esc(c.prefix)} – ${esc(nameOf(c))}</option>`).join('')}</select>
        <button type="button" class="btn" id="cat-adv">${icon('filter')} ${esc(t('filter'))}</button>
        <button type="button" class="btn btn-primary" id="cat-new">${icon('plus')} ${esc(t('new_book'))}</button>
      </div>
      <div class="toolbar">
        <div class="chips" id="cat-status">
          <button type="button" class="chip" data-status="" aria-pressed="${f.status === ''}">${esc(t('all'))}</button>
          ${STATUSES.map((s) => `<button type="button" class="chip" data-status="${s}" aria-pressed="${f.status === s}">${esc(t('status_' + s))}</button>`).join('')}
        </div>
        <span style="flex:1"></span>
        <span id="cat-bulk" class="no-print"></span>
        <button type="button" class="btn btn-sm" id="cat-export">${icon('download')} ${esc(t('export_filtered'))}</button>
      </div>
      <div class="card advanced ${cat.advancedOpen ? 'open' : ''}" id="cat-advanced">
        <label class="field">${esc(t('year_from'))}<input type="number" id="cat-yf" value="${esc(f.year_from)}"></label>
        <label class="field">${esc(t('year_to'))}<input type="number" id="cat-yt" value="${esc(f.year_to)}"></label>
        <label class="field">${esc(t('location_from'))}<input id="cat-lf" value="${esc(f.location_from)}" placeholder="Лі 50"></label>
        <label class="field">${esc(t('location_to'))}<input id="cat-lt" value="${esc(f.location_to)}" placeholder="Лі 120"></label>
        <button type="button" class="btn btn-ghost" id="cat-reset" style="align-self:flex-end">${esc(t('reset'))}</button>
      </div>
      <div class="card"><div class="table-wrap" id="cat-table"></div><div id="cat-pager"></div></div>`;

    const reload = (resetPage = true) => { if (resetPage) cat.page = 1; loadCatalog(root); };
    const onText = debounce(() => reload(), 280);

    $('#cat-q', root).addEventListener('input', (e) => { f.q = e.target.value.trim(); onText(); });
    $('#cat-category', root).addEventListener('change', (e) => { f.category = e.target.value; reload(); });
    $('#cat-adv', root).addEventListener('click', () => { cat.advancedOpen = !cat.advancedOpen; $('#cat-advanced', root).classList.toggle('open', cat.advancedOpen); });
    [['cat-yf', 'year_from'], ['cat-yt', 'year_to'], ['cat-lf', 'location_from'], ['cat-lt', 'location_to']].forEach(([id, key]) =>
      $('#' + id, root).addEventListener('input', (e) => { f[key] = e.target.value.trim(); onText(); }));
    $('#cat-reset', root).addEventListener('click', () => { resetCatalogFilter(); VIEWS.catalog.render(root); });
    $('#cat-new', root).addEventListener('click', () => openBookForm(null, () => loadCatalog(root)));
    $('#cat-status', root).addEventListener('click', (e) => {
      const chip = e.target.closest('[data-status]');
      if (!chip) return;
      f.status = chip.dataset.status;
      $$('#cat-status .chip', root).forEach((c) => c.setAttribute('aria-pressed', String(c.dataset.status === f.status)));
      reload();
    });
    $('#cat-export', root).addEventListener('click', () => {
      window.location.href = `${API}/export/books${qs({ ...f, sort_by: undefined, sort_dir: undefined, lang: state.lang })}`;
    });

    root.onclick = (e) => handleCatalogClick(e, root);
    root.onchange = (e) => {
      if (e.target.matches('[data-per-page]')) { cat.perPage = Number(e.target.value); reload(); }
      if (e.target.matches('[data-select-all]')) {
        cat.items.forEach((it) => (e.target.checked ? cat.selected.add(it.book.id) : cat.selected.delete(it.book.id)));
        $$('[data-select]', root).forEach((c) => { c.checked = e.target.checked; });
        updateBulk(root);
      }
      if (e.target.matches('[data-select]')) {
        const id = Number(e.target.dataset.select);
        if (e.target.checked) cat.selected.add(id); else cat.selected.delete(id);
        updateBulk(root);
      }
    };
    await loadCatalog(root);
  },
};

function updateBulk(root) {
  const n = cat.selected.size;
  $('#cat-bulk', root).innerHTML = n
    ? `<button type="button" class="btn btn-sm btn-primary" data-labels>${icon('tag')} ${esc(t('print_label'))} (${n})</button>`
    : '';
}

async function loadCatalog(root) {
  const table = $('#cat-table', root);
  if (!table) return;
  const requestId = (loadCatalog.seq = (loadCatalog.seq || 0) + 1);
  try {
    const data = await api(`/books${qs({ ...cat.f, page: cat.page, per_page: cat.perPage })}`);
    if (requestId !== loadCatalog.seq) return; // újabb keresés már fut
    cat.items = data.items;
    if (data.total_pages && cat.page > data.total_pages) { cat.page = data.total_pages; return loadCatalog(root); }
    renderCatalogTable(root, data);
  } catch (err) {
    table.innerHTML = emptyState(err.message, 'alert');
  }
}

function renderCatalogTable(root, data) {
  const f = cat.f;
  const arrow = (col) => (f.sort_by === col ? `<span class="arrow">${f.sort_dir === 'asc' ? '▲' : '▼'}</span>` : '');
  const th = ([label, col]) => col
    ? `<th class="sortable" data-sort="${col}" aria-sort="${f.sort_by === col ? (f.sort_dir === 'asc' ? 'ascending' : 'descending') : 'none'}">${esc(t(label))}${arrow(col)}</th>`
    : `<th>${esc(t(label))}</th>`;
  const allSelected = data.items.length > 0 && data.items.every((it) => cat.selected.has(it.book.id));

  const rows = data.items.map((it) => {
    const b = it.book;
    return `<tr class="clickable" data-open-book="${b.id}">
      <td><input type="checkbox" data-select="${b.id}" ${cat.selected.has(b.id) ? 'checked' : ''} aria-label="${esc(b.title)}" onclick="event.stopPropagation()" style="width:auto;min-height:0"></td>
      <td class="mono">${dash(b.location_code)}</td>
      <td><div class="title">${esc(b.title) || '—'}</div><div class="sub">${esc([b.author, b.publisher].filter(Boolean).join(' · '))}</div></td>
      <td>${b.category_prefix ? `<span class="tag" title="${esc(nameOf(it))}">${esc(b.category_prefix)}</span>` : dash('')}</td>
      <td class="mono">${b.publish_date_raw && String(b.publish_date_raw) !== String(b.publish_year) ? esc(b.publish_date_raw) : dash(b.publish_year)}</td>
      <td>${statusBadge(b.status)}</td>
    </tr>`;
  }).join('');

  $('#cat-table', root).innerHTML = data.items.length
    ? `<table><thead><tr>
         <th style="width:34px"><input type="checkbox" data-select-all ${allSelected ? 'checked' : ''} aria-label="${esc(t('all'))}" style="width:auto;min-height:0"></th>
         ${SORT_COLUMNS.map(th).join('')}</tr></thead><tbody>${rows}</tbody></table>`
    : emptyState(data.total === 0 && !hasCatalogFilter() ? t('empty_catalog') : t('no_results'), 'book');
  $('#cat-pager', root).innerHTML = data.items.length || data.total ? pagerHtml(data.page, data.total_pages, data.total, data.per_page) : '';
  updateBulk(root);
}

function hasCatalogFilter() {
  const f = cat.f;
  return !!(f.q || f.category || f.status || f.year_from || f.year_to || f.location_from || f.location_to);
}

function handleCatalogClick(e, root) {
  const sort = e.target.closest('[data-sort]');
  if (sort) {
    const col = sort.dataset.sort;
    if (cat.f.sort_by === col) cat.f.sort_dir = cat.f.sort_dir === 'asc' ? 'desc' : 'asc';
    else { cat.f.sort_by = col; cat.f.sort_dir = 'asc'; }
    loadCatalog(root);
    return;
  }
  const page = e.target.closest('[data-page]');
  if (page && !page.disabled) { cat.page = Number(page.dataset.page); loadCatalog(root); return; }
  if (e.target.closest('[data-labels]')) { openLabelsDialog(Array.from(cat.selected)); return; }
  const row = e.target.closest('[data-open-book]');
  if (row) openBookDrawer(Number(row.dataset.openBook), () => loadCatalog(root));
}

/* ----------------------------------------------------------- könyv-oldalpanel */

async function openBookDrawer(id, onChange) {
  let detail, history;
  try {
    [detail, history] = await Promise.all([api(`/books/${id}`), api(`/loans?book_id=${id}`)]);
  } catch (err) { toast(err.message, true); return; }

  const b = detail.book;
  const loan = detail.active_loan;
  const past = (history.returned || []);
  const categoryName = b.category_prefix ? `${b.category_prefix} – ${categoryLabel(b.category_prefix)}` : '';
  const refresh = () => { dlg.close(); if (onChange) onChange(); };

  const props = [
    ['location_code', `<span class="mono"><b>${esc(b.location_code || '—')}</b></span>`],
    ['author', dash(b.author)], ['publisher', dash(b.publisher)],
    ['publish_year', dash(b.publish_date_raw || b.publish_year)], ['page_count', dash(b.page_count)],
    ['illustrator', dash(b.illustrator)], ['isbn', dash(b.isbn)], ['category', dash(categoryName)],
    ['legacy_id', dash(b.legacy_id)], ['note', dash(b.note)],
  ].map(([k, v]) => `<dt>${esc(t(k))}</dt><dd>${v}</dd>`).join('');

  let loanBox = '';
  if (loan) {
    const over = daysBetween(new Date().toISOString(), loan.due_date) < 0;
    loanBox = `<div class="card card-pad" style="margin-bottom:16px;border-color:var(--${over ? 'danger' : 'warn'})">
      <div style="display:flex;gap:10px;align-items:center;justify-content:space-between;flex-wrap:wrap">
        <div><b>${esc(loan.member_name)}</b> <span class="muted mono">${esc(loan.member_card)}</span><br>
          <span class="muted">${esc(t('due_date'))}: ${esc(fmtDate(loan.due_date))}</span></div>
        <button type="button" class="btn btn-primary btn-sm" data-act="return">${icon('undo')} ${esc(t('return_book'))}</button></div></div>`;
  } else if (b.status === 'borrowed') {
    loanBox = `<div class="card card-pad" style="margin-bottom:16px;border-color:var(--warn)">${icon('alert')} ${esc(t('borrowed_without_loan'))}</div>`;
  }

  const queue = detail.reservations || [];
  const holder = queue.find((r) => r.status === 'ready');
  const canReserve = b.status === 'borrowed' || !!holder;
  const queueHtml = queue.length
    ? `<ul class="list" style="border:1px solid var(--border);border-radius:10px">${queue.map((r) => `
        <li><div class="grow"><b>${esc(r.member_name)}</b> <span class="mono muted">${esc(r.member_card)}</span>
          <div style="margin-top:2px">${reservationBadge(r)}</div></div>
          ${r.status === 'ready' ? `<button type="button" class="btn btn-sm btn-primary" data-act="res-lend" data-res="${r.id}">${icon('circulation')}</button>` : ''}
          <button type="button" class="btn btn-sm btn-icon" data-act="res-cancel" data-res="${r.id}" aria-label="${esc(t('cancel_reservation'))}">${icon('close')}</button></li>`).join('')}</ul>`
    : `<p class="muted">${esc(t('no_reservations'))}</p>`;

  const historyHtml = past.length
    ? `<ul class="list" style="border:1px solid var(--border);border-radius:10px">${past.slice(0, 15).map((l) => `
        <li><div class="grow"><b>${esc(l.member_name)}</b><div class="muted">${esc(fmtDate(l.borrowed_at))} → ${esc(fmtDate(l.returned_at))}</div></div></li>`).join('')}</ul>`
    : `<p class="muted">${esc(t('no_history'))}</p>`;

  const dlg = openDialog({
    title: b.title || t('book_details'),
    drawer: true,
    body: `<div style="margin-bottom:14px">${statusBadge(b.status)}</div>${loanBox}
      <dl class="props">${props}</dl>
      <h3 style="margin:22px 0 8px">${esc(t('waitlist'))}${queue.length ? ` <span class="badge info">${queue.length}</span>` : ''}</h3>${queueHtml}
      <h3 style="margin:22px 0 8px">${esc(t('history'))}</h3>${historyHtml}`,
    footer: `<div class="left">
        <button type="button" class="btn btn-danger" data-act="delete">${icon('trash')} ${esc(t('delete'))}</button></div>
      ${canReserve ? `<button type="button" class="btn" data-act="reserve">${icon('clock')} ${esc(t('reserve'))}</button>` : ''}
      ${b.status === 'available' && !holder ? `<button type="button" class="btn" data-act="lend">${icon('circulation')} ${esc(t('borrow'))}</button>` : ''}
      <button type="button" class="btn" data-act="label">${icon('tag')}</button>
      <button type="button" class="btn" data-act="status">${esc(t('status_change'))}</button>
      <button type="button" class="btn" data-act="duplicate">${icon('copy')}</button>
      <button type="button" class="btn btn-primary" data-act="edit">${icon('edit')} ${esc(t('edit'))}</button>`,
  });

  dlg.addEventListener('click', async (e) => {
    const act = e.target.closest('[data-act]')?.dataset.act;
    if (!act) return;
    if (act === 'edit') { dlg.close(); openBookForm(b, onChange); }
    else if (act === 'label') openLabelsDialog([b.id]);
    else if (act === 'status') openStatusDialog(b, refresh);
    else if (act === 'lend') { circ.pickBook = b; dlg.close(); circ.tab = 'active'; navigate('circulation'); }
    else if (act === 'return') { if (await returnLoan(loan.id)) refresh(); }
    else if (act === 'reserve') {
      openMemberPicker(t('reserve_for_member'), async (m) => {
        if (await attempt(() => api('/reservations', { method: 'POST', body: { book_id: b.id, member_id: m.id } }), 'reservation_created')) { dlg.close(); openBookDrawer(b.id, onChange); }
      });
    }
    else if (act === 'res-lend') { if (await lendReservation(queue.find((r) => String(r.id) === e.target.closest('[data-res]').dataset.res))) refresh(); }
    else if (act === 'res-cancel') { if (await cancelReservation(e.target.closest('[data-res]').dataset.res)) { dlg.close(); openBookDrawer(b.id, onChange); if (onChange) onChange(); } }
    else if (act === 'duplicate') {
      const created = await attempt(() => api(`/books/${b.id}/duplicate`, { method: 'POST' }));
      if (created) { dlg.close(); if (onChange) onChange(); openBookForm(created.book, onChange); }
    } else if (act === 'delete') {
      if (!(await confirmDialog(t('confirm_delete_book'), { danger: true, okLabel: t('delete') }))) return;
      if (await attempt(() => api(`/books/${b.id}`, { method: 'DELETE' }), 'success_deleted')) refresh();
    }
  });
}

function openStatusDialog(book, onDone) {
  const dlg = openDialog({
    title: t('status_change'),
    small: true,
    body: `<div class="chips" style="flex-direction:column;gap:8px">${STATUSES.map((s) => `
      <label class="check card" style="padding:10px 14px;cursor:pointer"><input type="radio" name="st" value="${s}" ${book.status === s ? 'checked' : ''}> ${statusBadge(s)}</label>`).join('')}</div>`,
    footer: `<button type="button" class="btn" data-close>${esc(t('cancel'))}</button><button type="button" class="btn btn-primary" id="st-save">${esc(t('save'))}</button>`,
  });
  $('#st-save', dlg).addEventListener('click', async () => {
    const value = $('input[name=st]:checked', dlg)?.value;
    if (!value || value === book.status) { dlg.close(); return; }
    if (await attempt(() => api(`/books/${book.id}/status`, { method: 'PUT', body: { status: value } }), 'success_saved')) { dlg.close(); onDone(); }
  });
}

/* --------------------------------------------------------------- könyv-űrlap */

function openBookForm(book, onSaved) {
  const isNew = !book;
  const b = book || {};
  const val = (v) => (v === null || v === undefined ? '' : esc(v));
  const originalYear = b.publish_year;
  const originalRaw = b.publish_date_raw;

  const dlg = openDialog({
    title: isNew ? t('new_book') : t('edit_book'),
    body: `<form id="book-form" class="form-grid" novalidate>
      <label class="field span-all"><span class="req">${esc(t('title'))}</span><input name="title" value="${val(b.title)}" required autofocus></label>
      <label class="field">${esc(t('author'))}<input name="author" value="${val(b.author)}"></label>
      <label class="field">${esc(t('publisher'))}<input name="publisher" value="${val(b.publisher)}"></label>
      <label class="field">${esc(t('category'))}<select name="category_prefix"><option value="">—</option>
        ${state.categories.map((c) => `<option value="${esc(c.prefix)}"${c.prefix === b.category_prefix ? ' selected' : ''}>${esc(c.prefix)} – ${esc(nameOf(c))}</option>`).join('')}</select></label>
      <label class="field">${esc(t('location_code'))}
        <span style="display:flex;gap:6px"><input name="location_code" value="${val(b.location_code)}">
        <button type="button" class="btn btn-icon" id="suggest-loc" title="${esc(t('next_free_location'))}">${icon('tag')}</button></span></label>
      <label class="field">${esc(t('publish_year'))}<input name="publish_year" type="number" value="${val(b.publish_year)}" placeholder="${val(originalRaw)}"></label>
      <label class="field">${esc(t('page_count'))}<input name="page_count" type="number" min="0" value="${val(b.page_count)}"></label>
      <label class="field">${esc(t('illustrator'))}<input name="illustrator" value="${val(b.illustrator)}"></label>
      <label class="field">${esc(t('isbn'))}<input name="isbn" value="${val(b.isbn)}"></label>
      <label class="field">${esc(t('legacy_id'))}<input name="legacy_id" type="number" value="${val(b.legacy_id)}"></label>
      <label class="field span-all">${esc(t('note'))}<textarea name="note">${val(b.note)}</textarea></label>
      <div id="dup-box" class="span-all" hidden></div>
      <p id="form-error" class="span-all" style="color:var(--danger);margin:0" hidden></p>
    </form>`,
    footer: `<button type="button" class="btn" data-close>${esc(t('cancel'))}</button>
             <button type="submit" form="book-form" class="btn btn-primary" id="book-save">${esc(t('save'))}</button>`,
  });

  const form = $('#book-form', dlg);
  $('#suggest-loc', dlg).addEventListener('click', async () => {
    const prefix = form.category_prefix.value;
    if (!prefix) { toast(t('select_category'), true); return; }
    const res = await attempt(() => api(`/categories/${encodeURIComponent(prefix)}/next-location`));
    if (res) form.location_code.value = res.suggested_location;
  });

  // Duplum-ellenőrzés új könyvnél: hasonló cím/ISBN esetén figyelmeztetés felvétel előtt.
  let acknowledged = null; // az az űrlap-állapot, amelyet a felhasználó már tudomásul vett
  const formKey = () => [form.title.value, form.author.value, form.isbn.value].map((v) => v.trim().toLowerCase()).join('|');
  let checkSeq = 0;
  const runDuplicateCheck = async () => {
    const seq = ++checkSeq;
    const title = form.title.value.trim();
    const isbn = form.isbn.value.trim();
    const box = $('#dup-box', dlg);
    if (title.length < 3 && isbn.length < 8) { box.hidden = true; return []; }
    let items = [];
    try {
      items = (await api('/books/check-duplicates', { method: 'POST', body: { title, author: strOrNull(form.author.value.trim()), isbn: strOrNull(isbn) } })).items;
    } catch (_) { return []; } // az ellenőrzés hibája ne akadályozza a felvételt
    if (seq !== checkSeq) return items;
    renderDuplicateBox(box, items);
    return items;
  };
  if (isNew) {
    const live = debounce(runDuplicateCheck, 450);
    ['title', 'author', 'isbn'].forEach((n) => form[n].addEventListener('input', () => {
      live();
      if (acknowledged && acknowledged !== formKey()) { acknowledged = null; $('#book-save', dlg).textContent = t('save'); }
    }));
    $('#dup-box', dlg).addEventListener('click', (e) => {
      const open = e.target.closest('[data-open-dup]');
      if (open) openBookDrawer(Number(open.dataset.openDup));
    });
  }

  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const d = formToObject(form);
    if (!d.title) { const el = $('#form-error', dlg); el.textContent = t('err_title_required'); el.hidden = false; form.title.focus(); return; }

    if (isNew && acknowledged !== formKey()) {
      const matches = await runDuplicateCheck();
      if (matches.length) {
        // Első kattintás: figyelmeztetés. Ugyanezen adatokkal a második kattintás már rögzít.
        acknowledged = formKey();
        $('#book-save', dlg).textContent = t('add_anyway');
        $('#dup-box', dlg).scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        return;
      }
    }

    const year = numOrNull(d.publish_year);
    // Az eredeti szöveges dátum ("1994-2005") megmarad, ha az évszámot nem módosították.
    let raw = originalRaw || null;
    if (year !== (originalYear ?? null)) raw = year === null ? null : String(year);

    const payload = {
      legacy_id: numOrNull(d.legacy_id), title: d.title, author: strOrNull(d.author), publisher: strOrNull(d.publisher),
      publish_year: year, publish_date_raw: raw, page_count: numOrNull(d.page_count), illustrator: strOrNull(d.illustrator),
      isbn: strOrNull(d.isbn), note: strOrNull(d.note), location_code: strOrNull(d.location_code),
      category_prefix: strOrNull(d.category_prefix),
    };
    $('#book-save', dlg).disabled = true;
    const ok = await attempt(() => (isNew
      ? api('/books', { method: 'POST', body: payload })
      : api(`/books/${b.id}`, { method: 'PUT', body: payload })), 'success_saved');
    $('#book-save', dlg).disabled = false;
    if (ok) { dlg.close(); if (onSaved) onSaved(); }
  });
}

/** A „hasonló könyv már van” figyelmeztetés kirajzolása az új könyv űrlapján. */
function renderDuplicateBox(box, items) {
  if (!items.length) { box.hidden = true; box.innerHTML = ''; return; }
  const reasonClass = { isbn: 'danger', title_exact: 'warn', title_similar: 'info' };
  box.hidden = false;
  box.innerHTML = `<div class="card card-pad" style="border-color:var(--warn);background:var(--warn-soft)">
    <div style="display:flex;gap:8px;align-items:center;font-weight:600">${icon('alert')} ${esc(t('duplicate_warning_title'))}</div>
    <p class="muted" style="margin:6px 0 10px;font-size:.88rem">${esc(t('duplicate_warning_hint'))}</p>
    <ul class="list" style="background:var(--surface);border:1px solid var(--border);border-radius:10px">${items.map((m) => `
      <li><div class="grow"><b>${esc(m.book.title)}</b>
        <div class="muted">${esc([m.book.author, m.book.publisher, m.book.publish_year].filter(Boolean).join(' · '))}${m.book.isbn ? ` · <span class="mono">${esc(m.book.isbn)}</span>` : ''}</div>
        <div style="margin-top:4px;display:flex;gap:6px;flex-wrap:wrap">
          <span class="badge ${reasonClass[m.reason] || ''}">${esc(t('dup_reason_' + m.reason))}</span>
          ${m.same_author === null || m.same_author === undefined ? '' : `<span class="badge">${esc(t(m.same_author ? 'dup_same_author' : 'dup_other_author'))}</span>`}
          ${statusBadge(m.book.status)}</div></div>
        <span class="mono muted">${esc(m.book.location_code || '')}</span>
        <button type="button" class="btn btn-sm" data-open-dup="${m.book.id}">${esc(t('book_details'))}</button></li>`).join('')}</ul>
  </div>`;
}
