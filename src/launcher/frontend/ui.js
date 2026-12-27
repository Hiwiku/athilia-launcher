export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

const motions = new WeakMap();

// Retarget from the visible frame when a click interrupts an entrance or exit.
export function animatePanel(panel, opening, finish) {
  const previous = motions.get(panel);
  const style = getComputedStyle(panel);
  const compact = document.body.classList.contains('glass') ? 'none' : 'translateY(-4px) scale(.97)';
  const closed = { opacity: 0, transform: compact };
  const open = { opacity: 1, transform: 'none' };
  const from = previous ? { opacity: style.opacity, transform: style.transform } : opening ? closed : open;
  previous?.cancel();
  motions.delete(panel);
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
    finish?.();
    return;
  }
  const motion = panel.animate([from, opening ? open : closed], {
    duration: opening ? 200 : 150,
    easing: style.getPropertyValue('--ease-out').trim(), fill: 'both',
  });
  motions.set(panel, motion);
  motion.onfinish = () => {
    if (motions.get(panel) !== motion) return;
    motions.delete(panel);
    finish?.();
    motion.cancel();
  };
}

export function selectTab(tabs, selected) {
  for (const tab of tabs) {
    const active = tab === selected;
    tab.classList.toggle('is-active', active);
    tab.setAttribute('aria-pressed', String(active));
  }
}
const MONTHS = ['янв', 'фев', 'мар', 'апр', 'мая', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек'];
const pending = new Map();
let sequence = 0;
if (window.ipc) {
  window.athiliaReply = (id, ok, value) => {
    const call = pending.get(id);
    if (!call) return;
    pending.delete(id);
    if (ok) call.resolve(value);
    else call.reject(Object.assign(new Error(value), { code: value }));
  };
}

export async function api(path, options = {}) {
  if (window.ipc) {
    let body = options.body || {};
    if (body instanceof Blob) {
      body = await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result.split(',')[1]);
        reader.onerror = reject;
        reader.readAsDataURL(body);
      });
    }
    const id = ++sequence;
    if (path.startsWith('/api/window/')) {
      window.ipc.postMessage(JSON.stringify([id, path, body]));
      return {};
    }
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify([id, path, body]));
    });
  }
  const config = { ...options, headers: { ...(options.headers || {}) } };
  if (config.body && typeof config.body !== 'string' && !(config.body instanceof FormData || config.body instanceof Blob)) {
    config.body = JSON.stringify(config.body);
    config.headers['Content-Type'] = 'application/json';
  }
  let response;
  try {
    response = await fetch(path, config);
  } catch (error) {
    const err = new Error('Локальный сервис лаунчера недоступен. Перезапустите лаунчер.');
    err.code = 'local_network';
    throw err;
  }
  let data = null;
  try { data = await response.json(); } catch { /* пустой ответ */ }
  if (!response.ok) {
    const detail = data && data.detail;
    let message = 'Не удалось выполнить запрос';
    let code = null;
    if (typeof detail === 'string') message = detail;
    else if (detail && typeof detail === 'object') {
      message = detail.message || detail.code || message;
      code = detail.code || null;
    }
    const err = new Error(message);
    err.status = response.status;
    err.code = code;
    err.detail = detail;
    throw err;
  }
  return data;
}

export function toast(title, text = '', type = 'ok') {
  const wrap = $('#toasts');
  if (!wrap) return;
  const el = document.createElement('div');
  el.className = `toast ${type === 'error' ? 'error' : ''}`;
  const icon = document.createElement('span');
  icon.className = 'toast-icon';
  icon.innerHTML = `<i data-lucide="${type === 'error' ? 'triangle-alert' : type === 'info' ? 'info' : 'check'}" aria-hidden="true"></i>`;
  const copy = document.createElement('div');
  copy.className = 'toast-copy';
  const strong = document.createElement('strong');
  strong.textContent = title;
  copy.append(strong);
  if (text) {
    const span = document.createElement('span');
    span.textContent = text;
    copy.append(span);
  }
  el.append(icon, copy);
  wrap.append(el);
  // A manual popover shares the window top layer with modal dialogs.
  wrap.hidePopover?.();
  wrap.showPopover?.();
  window.lucide?.createIcons();
  setTimeout(() => {
    el.classList.add('is-leaving');
    setTimeout(() => {
      el.remove();
      if (!wrap.childElementCount) wrap.hidePopover?.();
    }, 320);
  }, 4600);
}

export function formatDate(value) {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return `${date.getDate()} ${MONTHS[date.getMonth()]}`;
}

