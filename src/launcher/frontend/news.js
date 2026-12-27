import { $, $$, api, formatDate, animatePanel, selectTab } from './ui.js';

const state = { news: [], newsFilter: 'all', newsLoaded: false, newsOffline: false };
const TAG_LABEL = { update: 'Обновление', event: 'Событие', server: 'Сервер' };
let expiryTimer;
const read = new Set();
let loading = false;

function badge() {
  const count = state.news.filter(item => !read.has(item.id)).length;
  const button = $('#newsBtn');
  button.classList.toggle('unread', count > 0);
  button.title = count ? `Непрочитанных новостей: ${count}` : 'Новости';
  button.setAttribute('aria-label', button.title);
}

function renderNews() {
  const list = $('#newsList');
  if (!list) return;
  clearTimeout(expiryTimer);
  const now = Date.now();
  state.news = state.news.filter(item => !item.expires_at || item.expires_at * 1000 > now);
  badge();
  const next = Math.min(...state.news.filter(item => item.expires_at).map(item => item.expires_at * 1000));
  if (Number.isFinite(next)) expiryTimer = setTimeout(renderNews, Math.min(next - now, 2147483647));
  if ($('#newsPanel').hidden) return;
  const items = state.news.filter((item) => state.newsFilter === 'all' || item.tag === state.newsFilter);
  list.replaceChildren();
  if (!state.newsLoaded) {
    for (let i = 0; i < 3; i += 1) {
      const skeleton = document.createElement('div');
      skeleton.className = 'news-skeleton';
      list.append(skeleton);
    }
    return;
  }
  if (!items.length) {
    const empty = document.createElement('div');
    empty.className = 'news-empty';
    empty.innerHTML = '<i data-lucide="snowflake" aria-hidden="true"></i>';
    const span = document.createElement('span');
    span.textContent = state.newsOffline ? 'Нет связи с сервером новостей'
      : state.newsFilter === 'all' ? 'Пока нет новостей' : 'В этой категории пока нет новостей';
    empty.append(span);
    list.append(empty);
    window.lucide?.createIcons({ root: empty });
    return;
  }
  const fragment = document.createDocumentFragment();
  const rows = [];
  for (const item of items) {
    const article = document.createElement('article');
    article.className = 'news-item';
    article.dataset.tag = item.tag || 'update';
    article.tabIndex = 0;
    article.setAttribute('role', 'button');
    article.setAttribute('aria-expanded', 'false');
    const top = document.createElement('div');
    top.className = 'news-top';
    const chip = document.createElement('span');
    chip.className = 'tag-chip';
    chip.textContent = TAG_LABEL[item.tag] || 'Новость';
    const time = document.createElement('time');
    time.textContent = formatDate(item.published_at);
    top.append(chip, time);
    const title = document.createElement('h3');
    title.textContent = item.title || '';
    const text = document.createElement('p');
    text.textContent = item.text || '';
    const more = document.createElement('span');
    more.className = 'news-more';
    more.textContent = 'Читать полностью';
    article.append(top, title, text, more);
    fragment.append(article);
    if (!read.has(item.id)) {
      article.classList.add('unread');
      const mark = async () => {
        if (read.has(item.id)) return;
        read.add(item.id);
        article.classList.remove('unread');
        badge();
        try {
          await api(`/api/news/${item.id}/read`, { method: 'POST' });
        } catch {
          read.delete(item.id);
          article.classList.add('unread');
          badge();
        }
      };
      article.addEventListener('pointerenter', mark);
      article.addEventListener('focus', mark);
      article.addEventListener('click', mark);
    }
    rows.push({ article, text, more });
  }
  list.append(fragment);
  // Measure all cards before changing classes to avoid a forced layout per item.
  const overflow = rows.map(({text}) => text.scrollHeight > text.clientHeight);
  for (const [index, {article, more}] of rows.entries()) {
    if (!overflow[index]) {
      article.removeAttribute('tabindex');
      article.removeAttribute('role');
      article.removeAttribute('aria-expanded');
      continue;
    }
    article.classList.add('has-overflow');
    const toggle = () => {
      const expanded = article.classList.toggle('is-expanded');
      article.setAttribute('aria-expanded', String(expanded));
      more.textContent = expanded ? 'Свернуть' : 'Читать полностью';
    };
    article.addEventListener('click', toggle);
    article.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        toggle();
      }
    });
  }
}

async function loadNews() {
  if (loading) return;
  loading = true;
  const before = state.newsLoaded && JSON.stringify(state.news);
  const wasOffline = state.newsOffline;
  const refreshIcon = $('#newsRefresh svg');
  refreshIcon?.classList.add('spin');
  try {
    const result = await api('/api/news');
    for (const id of result.read || []) read.add(id);
    state.news = Array.isArray(result.items) ? result.items : [];
    state.newsOffline = Boolean(result.offline);
    state.newsLoaded = true;
    const offline = $('#newsOffline');
    if (offline) offline.hidden = !state.newsOffline;

  } catch (error) {
    state.newsLoaded = true;
    state.newsOffline = true;
    const offline = $('#newsOffline');
    if (offline) offline.hidden = false;

  } finally {
    loading = false;
    refreshIcon?.classList.remove('spin');
    if (wasOffline !== state.newsOffline || before !== JSON.stringify(state.news)) renderNews();
  }
}


export function bindPanel(button, panel, render) {
  let expanded = false;
  function showPanel(open) {
    if (expanded === open) return;
    expanded = open;
    button.setAttribute('aria-expanded', String(open));
    panel.inert = !open;
    if (panel.hidden) {
      panel.hidden = false;
      render();
    }
    animatePanel(panel, open, () => { panel.hidden = !expanded; });
  }
  button.onclick = () => showPanel(!expanded);
  document.addEventListener('click', e => {
    if (!expanded) return;
    const path = e.composedPath();
    if (!path.includes(panel) && !path.includes(button)) showPanel(false);
  });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && expanded && !$('dialog[open]')) {
      showPanel(false);
      button.focus();
    }
  });
  return showPanel;
}

export function bindNews() {
  loadNews();
  bindPanel($('#newsBtn'), $('#newsPanel'), renderNews);
  setInterval(() => {
    if (!document.hidden) loadNews();
  }, 20000);
  $('#newsRefresh')?.addEventListener('click', loadNews);
  $('#newsTabs')?.addEventListener('click', (event) => {
    const tab = event.target.closest('.news-tab');
    if (!tab) return;
    state.newsFilter = tab.dataset.tag || 'all';
    selectTab($$('#newsTabs .news-tab'), tab);
    renderNews();
  });
}
