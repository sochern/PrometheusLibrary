/* Prometheus Könyvtár – indulás, útválasztás, menü, billentyűparancsok. */
'use strict';

const NAV_ORDER = ['dashboard', 'catalog', 'circulation', 'members', 'reports', 'import', 'settings'];
let currentView = null;

function routeFromHash() {
  const name = location.hash.replace(/^#\/?/, '').split(/[?/]/)[0];
  return VIEWS[name] ? name : 'dashboard';
}

function navigate(name) {
  if (routeFromHash() === name && currentView === name) { renderRoute(); return; }
  location.hash = `#/${name}`; // a hashchange eseményre rajzolunk
}

function renderNav() {
  $('#nav').innerHTML = NAV_ORDER.map((name) => `
    <a href="#/${name}" data-view="${name}" ${currentView === name ? 'aria-current="page"' : ''}>
      ${icon(VIEWS[name].icon)}<span>${esc(t(VIEWS[name].title))}</span>
      ${name === 'circulation' && state.counts.overdue ? `<span class="count" title="${esc(t('stat_overdue'))}">${state.counts.overdue}</span>` : ''}</a>`).join('');
}

function updateNavBadges() { renderNav(); }

async function renderRoute() {
  const name = routeFromHash();
  currentView = name;
  document.body.classList.remove('nav-open');
  closeAllDialogs();
  renderNav();
  $('#page-title').textContent = t(VIEWS[name].title);
  const root = $('#view');
  root.onclick = null;
  root.onchange = null;
  try {
    await VIEWS[name].render(root);
  } catch (err) {
    root.innerHTML = emptyState(err.message, 'alert');
  }
}

async function refreshOverdueBadge() {
  try {
    const data = await api('/loans?state=overdue');
    state.counts.overdue = data.overdue.length;
    renderNav();
  } catch (_) { /* a jelvény nem kritikus */ }
}

async function setLanguage(lang) {
  await loadDictionary(lang);
  renderLangSwitch();
  renderThemeSwitch();
  applyStaticTranslations();
  $('#gs-ico').innerHTML = icon('search');
  await renderRoute();
}

function bindShell() {
  $('#menu-btn').innerHTML = icon('menu');
  $('#gs-ico').innerHTML = icon('search');
  $('#menu-btn').addEventListener('click', () => document.body.classList.toggle('nav-open'));
  $('#scrim').addEventListener('click', () => document.body.classList.remove('nav-open'));
  $('#lang-switch').addEventListener('click', (e) => { const b = e.target.closest('[data-lang]'); if (b) setLanguage(b.dataset.lang); });
  $('#theme-switch').addEventListener('click', (e) => { const b = e.target.closest('[data-theme-mode]'); if (b) setTheme(b.dataset.themeMode); });
  window.addEventListener('hashchange', renderRoute);

  // Globális keresés: Enter → katalógus a beírt kifejezéssel.
  $('#global-search').addEventListener('keydown', (e) => {
    if (e.key !== 'Enter') return;
    const q = e.target.value.trim();
    resetCatalogFilter();
    cat.f.q = q;
    e.target.value = '';
    e.target.blur();
    if (routeFromHash() === 'catalog') renderRoute(); else navigate('catalog');
  });

  document.addEventListener('keydown', (e) => {
    const tag = (e.target.tagName || '').toLowerCase();
    const typing = tag === 'input' || tag === 'textarea' || tag === 'select' || e.target.isContentEditable;
    if (e.key === '/' && !typing && !e.ctrlKey && !e.metaKey) { e.preventDefault(); $('#global-search').focus(); }
  });
}

async function boot() {
  bindShell();
  let stored = null;
  try { stored = localStorage.getItem('prometheus.lang'); } catch (_) { /* privát mód */ }

  // Beállítások (alapértelmezett nyelv, könyvtárnév) és verzió.
  const [settings, health] = await Promise.all([
    api('/settings').catch(() => null),
    fetch(`${API}/health`).then((r) => r.json()).catch(() => null),
  ]);
  state.settings = settings;
  state.version = health ? health.version : '';
  const lang = LANGS.some((l) => l.code === stored) ? stored : (settings && settings.default_language) || 'hu';

  await loadDictionary(lang);
  await refreshCategories();
  renderLangSwitch();
  renderThemeSwitch();
  applyStaticTranslations();
  $('#version').textContent = state.version ? `v${state.version}` : '';
  await renderRoute();
  refreshOverdueBadge();
}

boot();
