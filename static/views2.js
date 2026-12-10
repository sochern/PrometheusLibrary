/* Prometheus Könyvtár – nézetek, 2. rész: kölcsönzés, olvasók, riportok, import, beállítások. */
'use strict';

/* ================================================================== kölcsönzés */

const circ = { tab: 'active', pickBook: null, pickMember: null, today: '', readyByBook: new Map(), resById: new Map() };

function loanRow(l, tab) {
  const left = daysBetween(circ.today, l.due_date);
  const overdue = !l.returned_at && left < 0;
  const status = l.returned_at
    ? `<span class="badge">${esc(t('loan_returned_status'))}</span>`
    : dueBadge(left);
  const actions = l.returned_at ? '' : `
    <div class="row-actions">
      <button type="button" class="btn btn-sm" data-extend="${l.id}" title="${esc(t('renew'))}">${icon('clock')} +${state.settings?.extension_days || 14}</button>
      <button type="button" class="btn btn-sm btn-primary" data-return="${l.id}">${icon('undo')} ${esc(t('return_book'))}</button>
    </div>`;
  return `<tr ${overdue ? 'style="background:var(--danger-soft)"' : ''}>
    <td><div class="title">${esc(l.book_title)}</div><div class="sub mono">${esc(l.location_code || '')}${l.book_author ? ' · ' + esc(l.book_author) : ''}</div></td>
    <td><a href="#" data-member="${l.member_id}">${esc(l.member_name)}</a><div class="sub mono">${esc(l.member_card)}</div></td>
    <td class="mono">${esc(fmtDate(l.borrowed_at))}</td>
    <td class="mono">${esc(fmtDate(l.returned_at || l.due_date))}${l.extensions_count ? ` <span class="muted" title="${esc(t('extensions_count'))}">↻${l.extensions_count}</span>` : ''}</td>
    <td>${status}</td><td>${actions}</td></tr>`;
}

VIEWS.circulation = {
  icon: 'circulation',
  title: 'nav_circulation',
  async render(root) {
    root.innerHTML = skeleton(6);
    const [activeRes, returnedRes, resRes] = await Promise.all([
      api('/loans?state=active'),
      circ.tab === 'history' ? api('/loans?state=returned') : Promise.resolve({ returned: [] }),
      api('/reservations').catch(() => ({ items: [] })),
    ]);
    circ.today = activeRes.today;
    const reservations = resRes.items;
    const readyCount = reservations.filter((r) => r.status === 'ready').length;
    circ.resById = new Map(reservations.map((r) => [String(r.id), r]));
    circ.readyByBook = new Map(reservations.filter((r) => r.status === 'ready').map((r) => [r.book_id, r]));
    const active = activeRes.active;
    const overdue = active.filter((l) => daysBetween(circ.today, l.due_date) < 0);
    state.counts.overdue = overdue.length;
    updateNavBadges();

    const lists = { active, overdue, history: returnedRes.returned };
    const isRes = circ.tab === 'reservations';
    const rows = isRes ? reservations : (lists[circ.tab] || active);

    const resTable = () => `<table><thead><tr><th>${esc(t('book'))}</th><th>${esc(t('member'))}</th><th>${esc(t('created_at'))}</th><th>${esc(t('status'))}</th><th></th></tr></thead><tbody>
      ${reservations.map((r) => `<tr ${r.status === 'ready' ? 'style="background:var(--info-soft)"' : ''}>
        <td><div class="title">${esc(r.book_title)}</div><div class="sub mono">${esc(r.location_code || '')}</div></td>
        <td><a href="#" data-member="${r.member_id}">${esc(r.member_name)}</a><div class="sub">${esc([r.member_card, r.member_phone].filter(Boolean).join(' · '))}</div></td>
        <td class="mono">${esc(fmtDate(r.created_at))}</td><td>${reservationBadge(r)}</td>
        <td><div class="row-actions">
          ${r.status === 'ready' ? `<button type="button" class="btn btn-sm btn-primary" data-res-lend="${r.id}">${icon('circulation')} ${esc(t('borrow'))}</button>` : ''}
          <button type="button" class="btn btn-sm btn-icon" data-res-cancel="${r.id}" aria-label="${esc(t('cancel_reservation'))}">${icon('close')}</button></div></td></tr>`).join('')}
      </tbody></table>`;

    root.innerHTML = `
      <div class="grid cols-2" style="margin-bottom:16px">
        <section class="card card-pad">
          <h2 style="margin-bottom:12px">${icon('plus')} ${esc(t('quick_issue'))}</h2>
          <div class="grid" style="gap:12px">
            <div class="picker" id="pick-member-box"></div>
            <div class="picker" id="pick-book-box"></div>
            <div class="form-grid">
              <label class="field">${esc(t('loan_days'))}<input id="loan-days" type="number" min="1" max="365" placeholder="${state.settings?.loan_period_days || 30}"></label>
              <label class="field">${esc(t('note'))}<input id="loan-notes"></label>
            </div>
            <button type="button" class="btn btn-primary" id="loan-go">${icon('check')} ${esc(t('borrow'))}</button>
          </div>
        </section>
        <section class="card card-pad">
          <h2 style="margin-bottom:12px">${icon('undo')} ${esc(t('quick_return'))}</h2>
          <div class="picker"><input id="return-scan" autocomplete="off" placeholder="${esc(t('scan_return_placeholder'))}" aria-label="${esc(t('quick_return'))}">
            <div class="picker-results" id="return-results" hidden></div></div>
          <div class="stat-line" style="margin-top:22px">
            <div><b>${active.length}</b><span>${esc(t('loan_active'))}</span></div>
            <div><b style="color:var(--danger)">${overdue.length}</b><span>${esc(t('loan_overdue'))}</span></div>
          </div>
        </section>
      </div>
      <div class="tabs" role="tablist">
        ${[['active', active.length, ''], ['overdue', overdue.length, overdue.length ? 'danger' : ''], ['reservations', reservations.length, readyCount ? 'info' : ''], ['history', null, '']].map(([k, n, c]) => `
          <button type="button" role="tab" data-tab="${k}" aria-selected="${circ.tab === k}">${esc(t(k === 'active' ? 'loan_active' : k === 'overdue' ? 'loan_overdue' : k === 'reservations' ? 'reservations' : 'history'))}${n === null ? '' : `<span class="n ${c}">${n}</span>`}</button>`).join('')}
      </div>
      <div class="card"><div class="table-wrap">${isRes ? (rows.length ? resTable() : emptyState(t('no_reservations'), 'check')) : rows.length ? `<table><thead><tr>
        <th>${esc(t('book'))}</th><th>${esc(t('member'))}</th><th>${esc(t('borrowed_at'))}</th>
        <th>${esc(circ.tab === 'history' ? t('returned_at') : t('due_date'))}</th><th>${esc(t('status'))}</th><th></th></tr></thead>
        <tbody>${rows.map((l) => loanRow(l, circ.tab)).join('')}</tbody></table>` : emptyState(t(circ.tab === 'history' ? 'no_history' : 'no_active_loans'), 'check')}</div></div>`;

    renderPicks(root);
    bindCirculation(root, active);
  },
};

function renderPicks(root) {
  const memberBox = $('#pick-member-box', root);
  const bookBox = $('#pick-book-box', root);
  const selected = (ico, main, sub, key) => `<div class="selected-box">${icon(ico)}<div class="grow"><b>${esc(main)}</b><div class="muted">${esc(sub)}</div></div>
    <button type="button" class="btn btn-ghost btn-sm btn-icon" data-clear="${key}" aria-label="${esc(t('close'))}">${icon('close')}</button></div>`;

  memberBox.innerHTML = circ.pickMember
    ? selected('user', circ.pickMember.full_name, circ.pickMember.card_number, 'member')
    : `<input id="pick-member" autocomplete="off" placeholder="${esc(t('search_member'))}" aria-label="${esc(t('select_member'))}"><div class="picker-results" hidden></div>`;
  const held = circ.pickBook && circ.readyByBook.get(circ.pickBook.id);
  const heldNote = held
    ? `<div class="badge ${circ.pickMember && circ.pickMember.id === held.member_id ? 'ok' : 'warn'}" style="margin-top:6px">${esc(t('held_for'))}: ${esc(held.member_name)} · ${esc(t('hold_until'))}: ${esc(fmtDate(held.hold_until))}</div>`
    : '';
  bookBox.innerHTML = circ.pickBook
    ? selected('book', circ.pickBook.title, circ.pickBook.location_code || '', 'book') + heldNote
    : `<input id="pick-book" autocomplete="off" placeholder="${esc(t('search_book'))}" aria-label="${esc(t('select_book'))}"><div class="picker-results" hidden></div>`;
}

function bindCirculation(root, active) {
  const dropdown = (input, fetcher, renderItem, onPick) => {
    if (!input) return;
    const box = input.nextElementSibling;
    const run = debounce(async () => {
      const q = input.value.trim();
      if (q.length < 1) { box.hidden = true; return; }
      let items;
      try { items = await fetcher(q); } catch (err) { toast(err.message, true); return; }
      box.innerHTML = items.length ? items.map(renderItem).join('') : `<div class="empty" style="padding:14px">${esc(t('no_results'))}</div>`;
      box.hidden = false;
      $$('button[data-i]', box).forEach((btn) => btn.addEventListener('click', () => onPick(items[Number(btn.dataset.i)])));
    }, 220);
    input.addEventListener('input', run);
    input.addEventListener('keydown', (e) => { if (e.key === 'Escape') box.hidden = true; });
  };

  // A kiválasztó mezők kiválasztáskor újrarajzolódnak, ezért csak ezeket kötjük újra;
  // a többi kezelő (kölcsönzés, visszavétel) egyszer kerül felcsatolásra.
  const bindPickers = () => {
    dropdown($('#pick-member', root), async (q) => (await api(`/members/search${qs({ q, limit: 8 })}`)).items,
      (m, i) => `<button type="button" data-i="${i}" ${m.is_active ? '' : 'disabled'}><span class="grow"><b>${esc(m.full_name)}</b></span><span class="muted mono">${esc(m.card_number)}</span>${m.is_active ? '' : `<span class="badge">${esc(t('inactive'))}</span>`}</button>`,
      (m) => { circ.pickMember = m; renderPicks(root); bindPickers(); });

    dropdown($('#pick-book', root), async (q) => (await api(`/books${qs({ q, status: 'available', per_page: 8 })}`)).items,
      (it, i) => `<button type="button" data-i="${i}"><span class="grow"><b>${esc(it.book.title)}</b><div class="muted">${esc(it.book.author || '')}</div></span><span class="mono">${esc(it.book.location_code || '')}</span>${circ.readyByBook.has(it.book.id) ? `<span class="badge info">${esc(t('reserved_badge'))}</span>` : ''}</button>`,
      (it) => { circ.pickBook = it.book; renderPicks(root); bindPickers(); });

    $$('[data-clear]', root).forEach((btn) => btn.addEventListener('click', () => {
      if (btn.dataset.clear === 'member') circ.pickMember = null; else circ.pickBook = null;
      renderPicks(root); bindPickers();
    }));
  };
  bindPickers();

  // Gyors visszavétel: jelzet / ISBN / cím / olvasójegy alapján az aktív kölcsönzések között.
  const scan = $('#return-scan', root);
  const results = $('#return-results', root);
  const find = (q) => {
    const needle = q.trim().toLowerCase();
    if (!needle) return [];
    const exact = active.filter((l) => (l.location_code || '').toLowerCase() === needle || (l.member_card || '').toLowerCase() === needle);
    if (exact.length) return exact;
    return active.filter((l) => `${l.book_title} ${l.location_code || ''} ${l.member_name} ${l.member_card}`.toLowerCase().includes(needle)).slice(0, 8);
  };
  const doReturn = async (id) => {
    if (await returnLoan(id)) VIEWS.circulation.render(root);
  };
  scan.addEventListener('input', () => {
    const matches = find(scan.value);
    results.hidden = !scan.value.trim();
    results.innerHTML = matches.length ? matches.map((l) => `<button type="button" data-ret="${l.id}">
        <span class="grow"><b>${esc(l.book_title)}</b><div class="muted">${esc(l.member_name)}</div></span><span class="mono">${esc(l.location_code || '')}</span></button>`).join('')
      : `<div class="empty" style="padding:14px">${esc(t('no_matching_loan'))}</div>`;
  });
  scan.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter') return;
    const matches = find(scan.value);
    if (matches.length === 1) doReturn(matches[0].id);
    else if (!matches.length) toast(t('no_matching_loan'), true);
  });
  results.addEventListener('click', (e) => { const b = e.target.closest('[data-ret]'); if (b) doReturn(b.dataset.ret); });

  $('#loan-go', root).addEventListener('click', async () => {
    if (!circ.pickMember || !circ.pickBook) { toast(`${t('select_member')} + ${t('select_book')}`, true); return; }
    const days = numOrNull($('#loan-days', root).value);
    const ok = await attempt(() => api('/loans', { method: 'POST', body: {
      book_id: circ.pickBook.id, member_id: circ.pickMember.id, loan_days: days, notes: strOrNull($('#loan-notes', root).value.trim()),
    } }), 'loan_created');
    if (ok) { circ.pickBook = null; circ.pickMember = null; VIEWS.circulation.render(root); }
  });

  root.onclick = async (e) => {
    const tab = e.target.closest('[data-tab]');
    if (tab) { circ.tab = tab.dataset.tab; VIEWS.circulation.render(root); return; }
    const ret = e.target.closest('[data-return]');
    if (ret) { doReturn(ret.dataset.return); return; }
    const resLend = e.target.closest('[data-res-lend]');
    if (resLend) { if (await lendReservation(circ.resById.get(resLend.dataset.resLend))) VIEWS.circulation.render(root); return; }
    const resCancel = e.target.closest('[data-res-cancel]');
    if (resCancel) { if (await cancelReservation(resCancel.dataset.resCancel)) VIEWS.circulation.render(root); return; }
    const ext = e.target.closest('[data-extend]');
    if (ext) { if (await attempt(() => api(`/loans/${ext.dataset.extend}/extend`, { method: 'POST', body: {} }), 'loan_extended')) VIEWS.circulation.render(root); return; }
    const member = e.target.closest('[data-member]');
    if (member) { e.preventDefault(); openMemberDrawer(Number(member.dataset.member)); }
  };
}

/* ====================================================================== olvasók */

const mem = { q: '', activeOnly: false, page: 1, perPage: 25 };

VIEWS.members = {
  icon: 'members',
  title: 'nav_members',
  async render(root) {
    root.innerHTML = `
      <div class="toolbar">
        <div class="grow">${icon('search')}<input id="mem-q" type="search" autocomplete="off" value="${esc(mem.q)}" placeholder="${esc(t('search_member_placeholder'))}"></div>
        <label class="check"><input type="checkbox" id="mem-active" ${mem.activeOnly ? 'checked' : ''}> ${esc(t('active'))}</label>
        <button type="button" class="btn btn-sm" id="mem-export">${icon('download')} ${esc(t('export_members'))}</button>
        <button type="button" class="btn btn-primary" id="mem-new">${icon('plus')} ${esc(t('new_member'))}</button>
      </div>
      <div class="card"><div class="table-wrap" id="mem-table"></div><div id="mem-pager"></div></div>`;
    const reload = (reset = true) => { if (reset) mem.page = 1; loadMembers(root); };
    $('#mem-q', root).addEventListener('input', debounce((e) => { mem.q = e.target.value.trim(); reload(); }, 260));
    $('#mem-active', root).addEventListener('change', (e) => { mem.activeOnly = e.target.checked; reload(); });
    $('#mem-new', root).addEventListener('click', () => openMemberForm(null, () => loadMembers(root)));
    $('#mem-export', root).addEventListener('click', () => { window.location.href = `${API}/export/members${qs({ lang: state.lang })}`; });
    root.onclick = (e) => {
      const page = e.target.closest('[data-page]');
      if (page && !page.disabled) { mem.page = Number(page.dataset.page); loadMembers(root); return; }
      const row = e.target.closest('[data-open-member]');
      if (row) openMemberDrawer(Number(row.dataset.openMember), () => loadMembers(root));
    };
    root.onchange = (e) => { if (e.target.matches('[data-per-page]')) { mem.perPage = Number(e.target.value); reload(); } };
    await loadMembers(root);
  },
};

async function loadMembers(root) {
  const table = $('#mem-table', root);
  if (!table) return;
  const seq = (loadMembers.seq = (loadMembers.seq || 0) + 1);
  try {
    const data = await api(`/members${qs({ q: mem.q, active_only: mem.activeOnly ? 'true' : '', page: mem.page, per_page: mem.perPage })}`);
    if (seq !== loadMembers.seq) return;
    table.innerHTML = data.items.length ? `<table><thead><tr><th>${esc(t('card_number'))}</th><th>${esc(t('full_name'))}</th><th>${esc(t('email'))} / ${esc(t('phone'))}</th><th>${esc(t('member_since'))}</th><th>${esc(t('status'))}</th></tr></thead>
      <tbody>${data.items.map((m) => `<tr class="clickable" data-open-member="${m.id}">
        <td class="mono">${esc(m.card_number)}</td><td class="title">${esc(m.full_name)}</td>
        <td>${dash(m.email)}<div class="sub">${esc(m.phone || '')}</div></td>
        <td class="mono">${esc(fmtDate(m.created_at))}</td>
        <td><span class="badge ${m.is_active ? 'ok' : ''}">${esc(t(m.is_active ? 'active' : 'inactive'))}</span></td></tr>`).join('')}</tbody></table>` : emptyState(t('no_results'), 'members');
    $('#mem-pager', root).innerHTML = data.total ? pagerHtml(data.page, data.total_pages, data.total, data.per_page) : '';
  } catch (err) { table.innerHTML = emptyState(err.message, 'alert'); }
}

async function openMemberDrawer(id, onChange) {
  let m, reservations;
  try {
    [m, reservations] = await Promise.all([api(`/members/${id}`), api(`/reservations?member_id=${id}`).then((r) => r.items)]);
  } catch (err) { toast(err.message, true); return; }
  const refresh = () => { dlg.close(); if (onChange) onChange(); };
  const today = new Date().toISOString();

  const loanList = (items, withDue) => items.length
    ? `<ul class="list" style="border:1px solid var(--border);border-radius:10px">${items.slice(0, 20).map((l) => `
        <li><div class="grow"><b>${esc(l.book_title)}</b><div class="muted">${esc(fmtDate(l.borrowed_at))} → ${esc(fmtDate(l.returned_at || l.due_date))}</div></div>
        ${withDue ? `${dueBadge(daysBetween(today, l.due_date))}<button type="button" class="btn btn-sm" data-return="${l.id}">${icon('undo')}</button>` : ''}</li>`).join('')}</ul>`
    : `<p class="muted">${esc(t(withDue ? 'no_active_loans' : 'no_history'))}</p>`;

  const props = [['email', dash(m.email)], ['phone', dash(m.phone)], ['address', dash(m.address)], ['notes', dash(m.notes)],
    ['member_since', dash(fmtDate(m.created_at))], ['total_loans', dash(m.total_loans)]]
    .map(([k, v]) => `<dt>${esc(t(k))}</dt><dd>${v}</dd>`).join('');

  const dlg = openDialog({
    title: m.full_name, drawer: true,
    body: `<div style="margin-bottom:14px"><span class="badge ${m.is_active ? 'ok' : ''}">${esc(t(m.is_active ? 'active' : 'inactive'))}</span> <span class="mono muted">${esc(m.card_number)}</span></div>
      <dl class="props">${props}</dl>
      <h3 style="margin:22px 0 8px">${esc(t('active_loans'))}</h3>${loanList(m.active_loans, true)}
      <h3 style="margin:22px 0 8px">${esc(t('reservations'))}${reservations.length ? ` <span class="badge info">${reservations.length}</span>` : ''}</h3>
      ${reservations.length ? `<ul class="list" style="border:1px solid var(--border);border-radius:10px">${reservations.map((r) => `
        <li><div class="grow"><b>${esc(r.book_title)}</b><div style="margin-top:2px">${reservationBadge(r)}</div></div>
          <button type="button" class="btn btn-sm btn-icon" data-res-cancel="${r.id}" aria-label="${esc(t('cancel_reservation'))}">${icon('close')}</button></li>`).join('')}</ul>` : `<p class="muted">${esc(t('no_reservations'))}</p>`}
      <h3 style="margin:22px 0 8px">${esc(t('history'))}</h3>${loanList(m.history, false)}`,
    footer: `<div class="left"><button type="button" class="btn btn-danger" data-act="delete">${icon('trash')}</button>
        <button type="button" class="btn" data-act="toggle">${esc(t(m.is_active ? 'deactivate' : 'activate'))}</button></div>
      ${m.is_active ? `<button type="button" class="btn" data-act="lend">${icon('circulation')} ${esc(t('borrow'))}</button>` : ''}
      <button type="button" class="btn btn-primary" data-act="edit">${icon('edit')} ${esc(t('edit'))}</button>`,
  });
  dlg.addEventListener('click', async (e) => {
    const ret = e.target.closest('[data-return]');
    if (ret) { if (await returnLoan(ret.dataset.return)) { dlg.close(); openMemberDrawer(id, onChange); if (onChange) onChange(); } return; }
    const resCancel = e.target.closest('[data-res-cancel]');
    if (resCancel) { if (await cancelReservation(resCancel.dataset.resCancel)) { dlg.close(); openMemberDrawer(id, onChange); } return; }
    const act = e.target.closest('[data-act]')?.dataset.act;
    if (act === 'edit') { dlg.close(); openMemberForm(m, () => { if (onChange) onChange(); openMemberDrawer(id, onChange); }); }
    else if (act === 'toggle') { if (await attempt(() => api(`/members/${id}/active`, { method: 'PUT', body: { is_active: !m.is_active } }), 'success_saved')) refresh(); }
    else if (act === 'lend') { circ.pickMember = m; circ.tab = 'active'; dlg.close(); navigate('circulation'); }
    else if (act === 'delete') {
      if (!(await confirmDialog(t('confirm_delete_member'), { danger: true, okLabel: t('delete') }))) return;
      if (await attempt(() => api(`/members/${id}`, { method: 'DELETE' }), 'success_deleted')) refresh();
    }
  });
}

function openMemberForm(m, onSaved) {
  const isNew = !m;
  const x = m || {};
  const v = (val) => (val === null || val === undefined ? '' : esc(val));
  const dlg = openDialog({
    title: isNew ? t('new_member') : t('edit_member'),
    body: `<form id="member-form" class="form-grid" novalidate>
      <label class="field span-all"><span class="req">${esc(t('full_name'))}</span><input name="full_name" value="${v(x.full_name)}" required autofocus></label>
      <label class="field">${esc(t('card_number'))}<input name="card_number" value="${v(x.card_number)}" placeholder="${esc(t('generate_card'))}"></label>
      <label class="field">${esc(t('phone'))}<input name="phone" value="${v(x.phone)}" type="tel"></label>
      <label class="field span-all">${esc(t('email'))}<input name="email" value="${v(x.email)}" type="email"></label>
      <label class="field span-all">${esc(t('address'))}<input name="address" value="${v(x.address)}"></label>
      <label class="field span-all">${esc(t('notes'))}<textarea name="notes">${v(x.notes)}</textarea></label>
      <p id="form-error" class="span-all" style="color:var(--danger);margin:0" hidden></p></form>`,
    footer: `<button type="button" class="btn" data-close>${esc(t('cancel'))}</button><button type="submit" form="member-form" class="btn btn-primary">${esc(t('save'))}</button>`,
  });
  const form = $('#member-form', dlg);
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const d = formToObject(form);
    if (!d.full_name) { const el = $('#form-error', dlg); el.textContent = t('err_name_required'); el.hidden = false; return; }
    const payload = { full_name: d.full_name, card_number: strOrNull(d.card_number), email: strOrNull(d.email), phone: strOrNull(d.phone), address: strOrNull(d.address), notes: strOrNull(d.notes) };
    if (!isNew && !payload.card_number) delete payload.card_number;
    const ok = await attempt(() => (isNew ? api('/members', { method: 'POST', body: payload }) : api(`/members/${x.id}`, { method: 'PUT', body: payload })), 'success_saved');
    if (ok) { dlg.close(); if (onSaved) onSaved(); }
  });
}

/* ===================================================================== riportok */

VIEWS.reports = {
  icon: 'reports',
  title: 'nav_reports',
  async render(root) {
    root.innerHTML = skeleton(6);
    const [tb, tm] = await Promise.all([api('/reports/top-books?limit=10'), api('/reports/top-members?limit=10')]);
    const list = (items, main, sub, count) => items.length
      ? `<ul class="list">${items.map((i, n) => `<li><span class="muted mono" style="width:22px">${n + 1}</span><div class="grow"><b>${esc(main(i))}</b><div class="muted">${esc(sub(i))}</div></div><span class="badge info">${count(i)}</span></li>`).join('')}</ul>`
      : emptyState(t('no_results'), 'reports');

    root.innerHTML = `
      <div class="grid cols-2">
        <section class="card"><div class="card-head"><h2>${icon('book')} ${esc(t('top_books'))}</h2></div>${list(tb.items, (i) => i.title, (i) => [i.author, i.location_code].filter(Boolean).join(' · '), (i) => i.loan_count)}</section>
        <section class="card"><div class="card-head"><h2>${icon('members')} ${esc(t('top_members'))}</h2></div>${list(tm.items, (i) => i.full_name, (i) => i.card_number, (i) => i.loan_count)}</section>
      </div>
      <section class="card" style="margin-top:16px">
        <div class="card-head"><h2>${icon('print')} ${esc(t('inventory_sheet'))}</h2></div>
        <div class="card-pad"><div class="form-grid">
          <label class="field">${esc(t('inventory_by_category'))}<select id="inv-cat"><option value="">${esc(t('all'))}</option>${state.categories.map((c) => `<option value="${esc(c.prefix)}">${esc(c.prefix)} – ${esc(nameOf(c))}</option>`).join('')}</select></label>
          <label class="field">${esc(t('range_from'))}<input id="inv-from" placeholder="Лі 1"></label>
          <label class="field">${esc(t('range_to'))}<input id="inv-to" placeholder="Лі 120"></label>
          <div style="display:flex;gap:8px;align-items:flex-end;flex-wrap:wrap">
            <button type="button" class="btn btn-primary" id="inv-go">${esc(t('search'))}</button>
            <button type="button" class="btn" id="inv-print" disabled>${icon('print')} ${esc(t('print'))}</button>
            <button type="button" class="btn" id="inv-csv">${icon('download')} CSV</button></div>
        </div></div>
        <div id="inv-out"></div>
      </section>`;

    const params = () => ({ category: $('#inv-cat', root).value, from: $('#inv-from', root).value.trim(), to: $('#inv-to', root).value.trim() });
    let sheetHtml = '';
    $('#inv-go', root).addEventListener('click', async () => {
      const data = await attempt(() => api(`/inventory${qs(params())}`));
      if (!data) return;
      const rows = data.items;
      sheetHtml = `<h2 style="margin:0 0 4px">${esc(state.settings?.library_name || t('app_name'))} – ${esc(t('inventory_sheet'))}</h2>
        <p style="margin:0 0 10px">${esc(t('generated_at'))}: ${esc(fmtDate(data.generated_at))} · ${rows.length} ${esc(t('books').toLowerCase())}</p>
        <table style="width:100%;border-collapse:collapse;font-size:11pt">
        <thead><tr>${['sheet_number', 'location_code', 'title', 'author', 'status', 'signature'].map((k) => `<th style="border:1px solid #888;padding:4px 6px;background:#eee;color:#000;position:static">${esc(t(k))}</th>`).join('')}</tr></thead>
        <tbody>${rows.map((b, i) => `<tr><td style="border:1px solid #888;padding:3px 6px">${i + 1}</td><td style="border:1px solid #888;padding:3px 6px">${esc(b.location_code || '')}</td><td style="border:1px solid #888;padding:3px 6px">${esc(b.title)}</td><td style="border:1px solid #888;padding:3px 6px">${esc(b.author || '')}</td><td style="border:1px solid #888;padding:3px 6px">${esc(t('status_' + b.status))}</td><td style="border:1px solid #888;padding:3px 6px;width:90px"></td></tr>`).join('')}</tbody></table>`;
      $('#inv-out', root).innerHTML = rows.length ? `<div class="table-wrap" style="max-height:420px;overflow:auto;padding:0 20px 20px">${sheetHtml}</div>` : emptyState(t('no_results'));
      $('#inv-print', root).disabled = !rows.length;
    });
    $('#inv-print', root).addEventListener('click', () => { $('#print-sheet').innerHTML = sheetHtml; window.print(); });
    $('#inv-csv', root).addEventListener('click', () => { window.location.href = `${API}/export/inventory${qs({ ...params(), lang: state.lang })}`; });
  },
};

/* ================================================================ import / export */

const imp = { file: null };

VIEWS.import = {
  icon: 'import',
  title: 'nav_import',
  async render(root) {
    root.innerHTML = `
      <div class="grid cols-2">
        <section class="card card-pad">
          <h2 style="margin-bottom:12px">${icon('upload')} ${esc(t('import_title'))}</h2>
          <div class="dropzone" id="dz" tabindex="0" role="button">${icon('upload')}<div id="dz-text">${esc(imp.file ? `${t('selected_file')}: ${imp.file.name}` : t('drop_file_here'))}</div></div>
          <input type="file" id="imp-file" accept=".csv,text/csv,.txt" hidden>
          <div class="form-grid" style="margin-top:14px">
            <label class="field">${esc(t('dup_strategy'))}<select id="imp-strategy"><option value="skip">${esc(t('strategy_skip'))}</option><option value="overwrite">${esc(t('strategy_overwrite'))}</option></select></label>
            <label class="check" style="align-self:flex-end"><input type="checkbox" id="imp-auto" checked> ${esc(t('unknown_category_added'))}</label>
          </div>
          <div style="display:flex;gap:8px;margin-top:16px;flex-wrap:wrap">
            <button type="button" class="btn" id="imp-preview" ${imp.file ? '' : 'disabled'}>${icon('search')} ${esc(t('preview'))}</button>
            <button type="button" class="btn btn-primary" id="imp-run" ${imp.file ? '' : 'disabled'}>${icon('check')} ${esc(t('start_import'))}</button>
          </div>
          <p class="muted" style="font-size:.84rem;margin-bottom:0">${esc(t('csv_utf8_bom_note'))}</p>
        </section>
        <section class="card card-pad">
          <h2 style="margin-bottom:12px">${icon('download')} ${esc(t('export_ready'))}</h2>
          <div style="display:flex;flex-direction:column;gap:8px;align-items:flex-start">
            ${[['books', 'export_catalog'], ['loans', 'export_loans'], ['members', 'export_members']].map(([k, label]) => `<a class="btn" href="${API}/export/${k}?lang=${state.lang}">${icon('download')} ${esc(t(label))}</a>`).join('')}
          </div>
        </section>
      </div>
      <div id="imp-report" style="margin-top:16px"></div>`;

    const dz = $('#dz', root);
    const input = $('#imp-file', root);
    const setFile = (file) => { imp.file = file; VIEWS.import.render(root); };
    dz.addEventListener('click', () => input.click());
    dz.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); input.click(); } });
    input.addEventListener('change', () => input.files[0] && setFile(input.files[0]));
    ['dragenter', 'dragover'].forEach((ev) => dz.addEventListener(ev, (e) => { e.preventDefault(); dz.classList.add('over'); }));
    ['dragleave', 'drop'].forEach((ev) => dz.addEventListener(ev, (e) => { e.preventDefault(); dz.classList.remove('over'); }));
    dz.addEventListener('drop', (e) => { const f = e.dataTransfer.files[0]; if (f) setFile(f); });

    const run = async (dry) => {
      if (!imp.file) return;
      if (!dry && !(await confirmDialog(`${t('start_import')}: ${imp.file.name}?`))) return;
      const fd = new FormData();
      fd.append('file', imp.file);
      fd.append('strategy', $('#imp-strategy', root).value);
      fd.append('auto_create_categories', $('#imp-auto', root).checked ? '1' : '0');
      const report = await attempt(() => apiForm(dry ? '/import/preview' : '/import/run', fd), dry ? null : 'import_success');
      if (!report) return;
      if (!dry) { await refreshCategories(); }
      renderImportReport($('#imp-report', root), report);
    };
    $('#imp-preview', root).addEventListener('click', () => run(true));
    $('#imp-run', root).addEventListener('click', () => run(false));
  },
};

function renderImportReport(host, r) {
  const stat = (n, key, cls = '') => `<div><b class="${cls}">${n}</b><span>${esc(t(key))}</span></div>`;
  host.innerHTML = `<section class="card card-pad">
    <h2 style="margin-bottom:12px">${esc(t('import_report'))} ${r.dry_run ? `<span class="badge info">${esc(t('dry_run'))}</span>` : `<span class="badge ok">${esc(t('import_success'))}</span>`}</h2>
    <div class="stat-line">${stat(r.rows_read, 'rows_read')}${stat(r.rows_imported, 'rows_imported')}${stat(r.rows_updated, 'rows_updated')}
      ${stat(r.rows_duplicate, 'rows_duplicate')}${stat(r.rows_skipped_empty, 'rows_skipped_empty')}${stat(r.rows_failed, 'rows_failed', r.rows_failed ? 'danger' : '')}</div>
    ${r.problems && r.problems.length ? `<h3 style="margin:20px 0 8px">${esc(t('problem_rows'))} (${r.problems.length})</h3>
      <div class="table-wrap" style="max-height:340px;overflow:auto"><table><thead><tr><th>${esc(t('row_number'))}</th><th>${esc(t('title'))}</th><th>${esc(t('location_code'))}</th><th>${esc(t('reason'))}</th></tr></thead>
      <tbody>${r.problems.slice(0, 200).map((p) => `<tr><td class="mono">${p.row_number}</td><td>${esc(p.title)}</td><td class="mono">${esc(p.location_code)}</td><td>${esc(p.detail || p.kind)}</td></tr>`).join('')}</tbody></table></div>` : ''}
  </section>`;
}

/* =================================================================== beállítások */

VIEWS.settings = {
  icon: 'settings',
  title: 'nav_settings',
  async render(root) {
    const s = await api('/settings');
    state.settings = s;
    // Az óraszámot napokban mutatjuk, ha egész napra esik.
    const hours = s.auto_backup_interval_hours || 24;
    const intervalParts = hours % 24 === 0 ? { value: hours / 24, unit: 24 } : { value: hours, unit: 1 };
    const num = (name, key, min, max) => `<label class="field">${esc(t(key))}<input type="number" name="${name}" min="${min}" max="${max}" value="${s[name]}"></label>`;
    root.innerHTML = `
      <div class="grid cols-2">
        <form class="card card-pad" id="settings-form">
          <h2 style="margin-bottom:14px">${icon('settings')} ${esc(t('settings_title'))}</h2>
          <div class="form-grid">
            <label class="field span-all">${esc(t('library_name'))}<input name="library_name" value="${esc(s.library_name)}"></label>
            ${num('loan_period_days', 'loan_period_days', 1, 365)}${num('max_loans_per_member', 'max_loans_per_member', 1, 100)}
            ${num('extension_days', 'extension_days', 1, 365)}${num('due_soon_days', 'due_soon_days', 1, 60)}
            ${num('reservation_hold_days', 'reservation_hold_days', 1, 60)}${num('max_reservations_per_member', 'max_reservations_per_member', 1, 50)}
            <label class="field">${esc(t('default_language'))}<select name="default_language">${LANGS.map((l) => `<option value="${l.code}"${s.default_language === l.code ? ' selected' : ''}>${l.name}</option>`).join('')}</select></label>
            <label class="field">${esc(t('currency'))}<input name="currency" value="${esc(s.currency)}" maxlength="8"></label>
          </div>
          <div style="margin-top:16px"><button type="submit" class="btn btn-primary">${esc(t('save'))}</button></div>
        </form>
        <section class="card card-pad">
          <h2 style="margin-bottom:12px">${icon('download')} ${esc(t('backup_db'))}</h2>
          <p class="muted" style="margin-top:0">${esc(t('backup_hint'))}</p>
          <a class="btn btn-primary" href="${API}/backup" download>${icon('download')} ${esc(t('download_backup'))}</a>
          <p class="muted" style="font-size:.84rem">${esc(t('restore_hint'))}</p>
          <hr style="border:0;border-top:1px solid var(--border);margin:18px 0">
          <dl class="props"><dt>${esc(t('version'))}</dt><dd class="mono">${esc(state.version)}</dd></dl>
        </section>
      </div>
      <section class="card" id="auto-backup" style="margin-top:16px">
        <div class="card-head"><h2>${icon('clock')} ${esc(t('auto_backup'))}</h2></div>
        <div class="card-pad">
          <p class="muted" style="margin-top:0">${esc(t('auto_backup_hint'))}</p>
          <form id="backup-form" class="form-grid" novalidate>
            <label class="check span-all"><input type="checkbox" name="enabled" ${s.auto_backup_enabled ? 'checked' : ''}> <b>${esc(t('auto_backup_enable'))}</b></label>
            <label class="field">${esc(t('auto_backup_interval'))}
              <span style="display:flex;gap:6px"><input type="number" name="every" min="1" max="720" value="${intervalParts.value}" required>
                <select name="unit" style="width:auto"><option value="1"${intervalParts.unit === 1 ? ' selected' : ''}>${esc(t('hours'))}</option><option value="24"${intervalParts.unit === 24 ? ' selected' : ''}>${esc(t('days'))}</option></select></span></label>
            <label class="field">${esc(t('auto_backup_keep'))}<input type="number" name="keep" min="1" max="365" value="${s.auto_backup_keep}" required></label>
            <div style="display:flex;gap:8px;align-items:flex-end;flex-wrap:wrap">
              <button type="submit" class="btn btn-primary">${esc(t('save'))}</button>
              <button type="button" class="btn" id="backup-now">${icon('download')} ${esc(t('backup_now'))}</button></div>
          </form>
        </div>
        <div class="card-head" style="border-top:1px solid var(--border)"><h3>${esc(t('stored_backups'))}</h3><span class="muted mono" id="backup-dir" style="font-size:.82rem"></span></div>
        <div id="backup-list">${skeleton(2)}</div>
      </section>`;
    $('#settings-form', root).addEventListener('submit', async (e) => {
      e.preventDefault();
      const d = formToObject(e.target);
      const body = { library_name: d.library_name, currency: d.currency, default_language: d.default_language };
      ['loan_period_days', 'max_loans_per_member', 'extension_days', 'due_soon_days', 'reservation_hold_days', 'max_reservations_per_member'].forEach((k) => { body[k] = Number(d[k]); });
      const saved = await attempt(() => api('/settings', { method: 'PUT', body }), 'settings_saved');
      if (saved) { state.settings = saved; applyStaticTranslations(); }
    });

    $('#backup-form', root).addEventListener('submit', async (e) => {
      e.preventDefault();
      const d = formToObject(e.target);
      const hours = Math.round(Number(d.every) * Number(d.unit));
      if (!(hours >= 1 && hours <= 720)) { toast(`${t('auto_backup_interval')}: 1–720 ${t('hours')}`, true); return; }
      const saved = await attempt(() => api('/settings', { method: 'PUT', body: {
        auto_backup_enabled: e.target.enabled.checked,
        auto_backup_interval_hours: hours,
        auto_backup_keep: Number(d.keep),
      } }), 'settings_saved');
      if (saved) state.settings = saved;
    });

    const list = () => loadBackupList(root);
    const nowBtn = $('#backup-now', root);
    nowBtn.addEventListener('click', async () => {
      // (az `event.currentTarget` az await után már null, ezért külön változóban tartjuk)
      nowBtn.disabled = true;
      await attempt(() => api('/backups', { method: 'POST' }), 'backup_created');
      nowBtn.disabled = false;
      list();
    });
    $('#backup-list', root).addEventListener('click', async (e) => {
      const del = e.target.closest('[data-del-backup]');
      if (!del) return;
      if (!(await confirmDialog(t('confirm_delete_backup'), { danger: true, okLabel: t('delete') }))) return;
      if (await attempt(() => api(`/backups/${encodeURIComponent(del.dataset.delBackup)}`, { method: 'DELETE' }), 'success_deleted')) list();
    });
    list();
  },
};

function fmtSize(bytes) {
  if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

async function loadBackupList(root) {
  const host = $('#backup-list', root);
  if (!host) return;
  try {
    const data = await api('/backups');
    $('#backup-dir', root).textContent = data.directory ? `${t('backup_folder')}: ${data.directory}` : '';
    host.innerHTML = data.items.length
      ? `<div class="table-wrap"><table><thead><tr><th>${esc(t('created_at'))}</th><th>${esc(t('status'))}</th><th class="num">${esc(t('file_size'))}</th><th></th></tr></thead><tbody>
          ${data.items.map((b) => `<tr><td class="mono">${esc(b.created_at)}</td>
            <td><span class="badge ${b.kind === 'auto' ? 'info' : ''}">${esc(t('backup_kind_' + b.kind))}</span></td>
            <td class="num mono">${fmtSize(b.size_bytes)}</td>
            <td><div class="row-actions">
              <a class="btn btn-sm" href="${API}/backups/${encodeURIComponent(b.name)}" download>${icon('download')}</a>
              <button type="button" class="btn btn-sm btn-danger btn-icon" data-del-backup="${esc(b.name)}" aria-label="${esc(t('delete'))}">${icon('trash')}</button></div></td></tr>`).join('')}
        </tbody></table></div>`
      : emptyState(t('no_backups'), 'folder');
  } catch (err) { host.innerHTML = emptyState(err.message, 'alert'); }
}

async function refreshCategories() {
  try { state.categories = (await api('/categories')).items; } catch (_) { /* marad a régi */ }
}

/* ------------------------------------------------------------ olvasó-választó */

/** Keresős olvasóválasztó ablak; a kiválasztott aktív olvasóval hívja az `onPick`-et. */
function openMemberPicker(title, onPick) {
  const dlg = openDialog({
    title,
    small: true,
    body: `<div class="picker"><input id="mp-q" autocomplete="off" placeholder="${esc(t('search_member'))}" aria-label="${esc(t('select_member'))}">
      <div id="mp-results" style="margin-top:8px"></div></div>`,
  });
  const input = $('#mp-q', dlg);
  const box = $('#mp-results', dlg);
  const run = debounce(async () => {
    const q = input.value.trim();
    if (!q) { box.innerHTML = ''; return; }
    try {
      const items = (await api(`/members/search${qs({ q, limit: 8 })}`)).items.filter((m) => m.is_active);
      box.innerHTML = items.length
        ? `<div class="card" style="overflow:hidden">${items.map((m, i) => `<button type="button" data-i="${i}" class="btn btn-ghost" style="width:100%;justify-content:space-between;border-radius:0"><b>${esc(m.full_name)}</b><span class="muted mono">${esc(m.card_number)}</span></button>`).join('')}</div>`
        : emptyState(t('no_results'));
      $$('button[data-i]', box).forEach((btn) => btn.addEventListener('click', () => { dlg.close(); onPick(items[Number(btn.dataset.i)]); }));
    } catch (err) { toast(err.message, true); }
  }, 220);
  input.addEventListener('input', run);
  input.focus();
}
