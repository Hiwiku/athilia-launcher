import { renderHead } from './head.js';
import { $, $$, api, toast, animatePanel, selectTab } from './ui.js';
import { bindAuth } from './auth.js';
import { bindMarket, marketState, marketSources, openPresetFolder } from './market.js';
import { bindNews } from './news.js';
import { bindGallery } from './gallery.js';
import { launchAction } from './launch.js';
import { setBackdrop, setGlass } from './glass.js';

let stopTwofa, startTwofa;
const state = {
  app: null,
  auth: null,
  settings: null,
  client: null,
  update: null,
  server: null,

  booted: false,
  busy: null,
  needsDownload: false,
  updateInstalling: false,
};

function renderServer() {
  const server = state.server || {};
  const text = $('#serverText');
  const pill = $('#serverPill');
  if (!text || !pill) return;
  if (server.online === true) {
    text.innerHTML = `<b>${Number(server.players) || 0}</b> / ${Number(server.max) || 0} онлайн`;
    pill.title = [
      server.version ? `Версия: ${server.version}` : null,
      `Игроков: ${server.players}/${server.max}`,
      server.latency != null ? `Пинг: ${server.latency} мс` : null,
    ].filter(Boolean).join('\n');
  } else if (server.online === false) {
    text.textContent = 'сервер недоступен';
    pill.title = 'Сервер не отвечает';
  } else {
    text.textContent = 'проверяем сервер…';
    pill.title = 'Проверяем сервер…';
  }
}

async function refreshServer() {
  if (state.checkingServer) return;
  state.checkingServer = true;
  try {
    state.server = await api('/api/server/status');
  } catch {
    state.server = { online: false };
  }
  state.checkingServer = false;
  playAction();
  renderServer();
}

function renderSettingsFields() {
  if (!state.settings) return;
  const updateToggle = $('#setAutoUpdate');
  if (updateToggle && document.activeElement !== updateToggle) updateToggle.checked = state.settings.auto_update !== false;
  $('#setGlass').checked = state.settings.liquid_glass !== false;
  $('#modrinth').checked = state.settings.modrinth !== false;
  $('#curseforge').checked = Boolean(state.settings.curseforge);
  marketSources(state.settings);
  document.documentElement.dataset.theme = $('#setGlass').checked ? 'dark' : state.settings.theme || 'dark';
  setGlass($('#setGlass').checked);
  for (const radio of $$('input[name="theme"], input[name="after_launch"]')) {
    if (radio.name === 'theme') radio.disabled = $('#setGlass').checked;
    const value = state.settings[radio.name] ?? (radio.name === 'theme' ? 'dark' : 'hide');
    radio.checked = value === radio.value;
  }
  const group = document.querySelector('input[name="closeBehavior"]')?.closest('section');
  if (group) group.hidden = state.app?.platform === 'windows';
  const behavior = state.settings.close_behavior || 'minimize';
  for (const radio of $$('input[name="closeBehavior"]')) {
    if (document.activeElement !== radio) radio.checked = radio.value === behavior;
  }
}

function renderAccount() {
  const auth = state.auth || {};
  const user = auth.user || {};
  const nick = user.minecraft_nickname || 'путник';
  $('#accountNick').textContent = nick;
  $('#settingsNick').textContent = nick;
  renderHead(user);
}

function renderUpdate() {
  const update = state.update || {};
  const busy = update.downloading || update.installing || state.updateInstalling;
  $('#updateBanner').hidden = !busy;
  $('#updateBtn').hidden = !update.available || !update.installer || busy;
  $('#updateStatus').textContent = update.error || (update.installed ? 'Установлено · перезапустите лаунчер'
    : busy ? 'Установка…'
    : update.checking ? 'Проверяем…'
    : update.available ? 'Доступна версия ' + update.latest.version
    : update.checked ? 'Актуальная версия' : '—');
}

function updateSettingsFields() {
  renderSettingsFields();
  const app = state.app || {};
  const set = (id, text) => { const el = $(id); if (el) el.textContent = text; };
  set('#appVersion', app.version ? `v${app.version}` : '—');
  set('#appPlatform', ({windows:'Windows', linux:'Linux', arch:'Arch Linux', deb:'Debian / Ubuntu'})[app.platform] || '—');
  set('#version', app.version ? 'Лаунчер  ·  v' + app.version : '');
  set('#appServer', app.server_host || '—');
}

function playAction() {
  const { action, label, note, progress } = launchAction(state);
  const button = $('#playBtn');
  button.disabled = !action;
  button.dataset.action = action || '';
  $('#playLabel').textContent = label;
  $('#playSub').textContent = note || '';

  let icon = 'construction';
  if (action) icon = action === 'launch' ? 'play' : action === 'stop' ? 'square' : 'download';
  else if (progress !== undefined || state.launching || state.busy) icon = 'spinner';
  const slot = $('#playIcon');
  if (icon === slot.dataset.icon) return;
  slot.dataset.icon = icon;
  slot.innerHTML = icon === 'spinner' ? '<span class="spinner"></span>' : `<i data-lucide="${icon}"></i>`;
  window.lucide?.createIcons();
}

function render() {
  const auth = state.auth || { logged_in: false };
  const authView = $('#authView');
  const mainView = $('#mainView');
  if (authView && mainView) {
    const showMain = Boolean(auth.logged_in || state.gamePid);
    authView.hidden = showMain;
    mainView.hidden = !showMain;
  }
  renderServer();
  if (!auth.logged_in) renderHead(null);
  $('#brand').hidden = Boolean(auth.logged_in);
  $('#accountChip').hidden = !auth.logged_in;
  if (!auth.logged_in) closeDialog($('#profileModal'));
  if (!auth.logged_in) state.needsDownload = false;
  renderUpdate();
  if (auth.logged_in) renderAccount();
  if (auth.logged_in || state.gamePid) playAction();
  $('#logoutBtn').disabled = Boolean(state.gamePid || state.launching);
  updateSettingsFields();

  $('#bootOverlay').hidden = state.booted;
}

let pollingState = false;
let lastSnapshot;
async function refreshState() {
  if (pollingState) return;
  pollingState = true;
  try {
    const data = await api('/api/state');
    const snapshot = JSON.stringify(data);
    if (snapshot === lastSnapshot && state.booted && !state.busy && !state.launching) return;
    lastSnapshot = snapshot;

    const wasInstalling = state.client?.in_progress;
    state.launching = data.launching;
    state.gamePid = data.game_pid;
    state.app = data.app;
    if (window.ipc) marketState(data);
    state.auth = data.auth;
    renderAccounts(data);
    state.settings = data.settings;
    state.client = data.client;
    state.update = data.update || {};
    state.server = data.server || state.server;
    if (!state.booted && data.pending && !data.auth.logged_in) {
      const remaining = data.pending.expires - Date.now() / 1000;
      if (remaining > 0) startTwofa(data.pending.challenge, remaining);
    }
    state.booted = true;
    render();
    if (wasInstalling && !data.client.in_progress) {
      if (data.client.error) toast('Не удалось установить клиент', data.client.error, 'error');
      else if (data.client.completed || data.client.installed) toast('Клиент установлен', 'Minecraft и Fabric готовы к запуску.');
    }
  } catch (error) {
    if (!state.booted) {
      const bootText = $('.boot-text');
      if (bootText) bootText.textContent = error.message || 'Нет связи с локальным сервисом';
    }
  } finally {
    pollingState = false;
  }
}


async function runGameAction() {
  const { action } = launchAction(state);
  if (!action || state.busy) return;
  const installing = action === 'install';
  const stopping = action === 'stop';
  state.busy = stopping ? 'stopping' : installing ? 'installing' : 'launching';
  playAction();
  try {
    const result = await api(stopping ? '/api/game/stop' : installing ? '/api/client/install' : '/api/launch', {
      method: 'POST',
      body: action === 'download' ? { install_missing: true } : {},
    });
    state.needsDownload = false;
    if (!installing) state.gamePid = result.pid || null;
  } catch (error) {
    if (error.code === 'guard_needs_install') state.needsDownload = true;
    else toast(stopping ? 'Не удалось остановить игру' : installing ? 'Ошибка установки' : 'Не удалось запустить игру', error.message, 'error');
  } finally {
    state.busy = null;
    await refreshState();
    playAction();
  }
}

async function saveSetting(changes, revert) {
  lastSnapshot = null;
  try {
    const saved = await api('/api/settings', { method: 'POST', body: changes });
    state.settings = saved;
    renderSettingsFields();
  } catch (error) {
    toast('Не удалось сохранить настройку', error.message, 'error');
    if (revert) revert();
    await refreshState();
  }
}

async function accountAction(action,id) {
  try {
    await api('/api/account',{method:'POST',body:{action,id}});
    $('#loginPass').value = '';
    $('#loginNick').value = '';
    if (action !== 'forget') await closeDialog($('#profileModal'));
    state.server = null;
    await refreshState();
    refreshServer();
  } catch (error) { toast('Аккаунты',error.message,'error'); }
}

let accountKey;
function renderAccounts(data) {
  const locked = Boolean(data.game_pid || data.launching || data.pending);
  const key = JSON.stringify([locked, data.auth.user?.minecraft_uuid, data.accounts]);
  if (key === accountKey) return;
  accountKey = key;
  $('#addProfile').disabled = locked;
  $('#addProfile').onclick = () => accountAction('add');
  for (const list of [$('#savedLogins'),$('#savedProfiles')]) {
    list.replaceChildren();
    for (const [id,name] of Object.entries(data.accounts || {})) {
      if (id === data.auth.user?.minecraft_uuid) continue;
      const row = document.createElement('div');
      for (const [label,action] of [[name,'switch'],['Убрать','forget']]) {
        const button = document.createElement('button');
        button.type = 'button';
        button.disabled = locked;
        button.textContent = label;
        button.setAttribute('aria-label', (action === 'switch' ? 'Войти как ' : 'Убрать аккаунт ') + name);
        button.onclick = () => accountAction(action,id);
        row.append(button);
      }
      list.append(row);
    }
  }
}

async function logout() {
  const modal = $('#profileModal');
  try {
    await api('/api/auth/logout', { method: 'POST', body: {} });

  } catch (error) {
    toast('Не удалось выйти', error.message, 'error');
    return;
  }
  closeDialog(modal);
  stopTwofa();
  await refreshState();
  toast('Вы вышли из аккаунта', 'Сессия удалена с этого устройства.');
}

async function checkUpdate() {
  const button = $('#updateCheckBtn');
  if (button) button.disabled = true;
  try {
    state.update = await api('/api/update/check', { method: 'POST', body: {} });
    renderUpdate();
    if (state.update.error) toast('Не удалось обновить лаунчер', state.update.error, 'error');
    else if (state.update.installing || state.update.installed) return;
    else if (state.update.available) toast('Есть обновление', `Доступна версия v${state.update.latest?.version}.`);
    else toast('Обновлений нет', 'У вас установлена актуальная версия.', 'info');
  } catch (error) {
    toast('Не удалось проверить обновления', error.message, 'error');
  } finally {
    if (button) button.disabled = false;
  }
}

async function installUpdate() {
  if (state.updateInstalling) return;
  state.updateInstalling = true;
  renderUpdate();
  try {
    await api('/api/update/install', { method: 'POST', body: {} });
    await refreshState();
  } catch (error) {
    toast('Не удалось установить обновление', error.message, 'error');
  } finally {
    state.updateInstalling = false;
    renderUpdate();
  }
}


let autoUpdateVersion;
async function autoUpdate() {
  if (state.settings?.auto_update === false || state.updateInstalling
      || state.busy || state.launching || state.gamePid || document.hidden) return;
  try {
    const info = await api('/api/update/check', { method: 'POST', body: {} });
    if (state.settings?.auto_update === false) return;
    state.update = info;
    renderUpdate();
    if (!info.available || !info.installer || info.installed || info.installing
        || autoUpdateVersion === info.latest?.version
        || state.busy || state.launching || state.gamePid) return;
    autoUpdateVersion = info.latest?.version;
    await installUpdate();
  } catch {
    // A temporary network error should not interrupt the launcher.
  }
}

const closing = new WeakMap();

function openDialog(dialog) {
  if (dialog.open) return;
  dialog.showModal();
  animatePanel(dialog, true);
}

async function closeDialog(dialog) {
  if (!dialog.open) return;
  if (closing.has(dialog)) return closing.get(dialog);
  const done = new Promise(resolve => animatePanel(dialog, false, resolve));
  closing.set(dialog, done);
  await done;
  closing.delete(dialog);
  dialog.close();
}

function bindEvents() {
  document.addEventListener('keydown', event => {
    if (event.key === 'Tab' && !event.altKey && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
    }
  }, true);
  ({ stopTwofa, startTwofa } = bindAuth(refreshState));
  bindNews();
  if (window.ipc) {
    bindMarket();
    $('.titlebar').addEventListener('mousedown', event => {
      if (event.button === 0 && !event.target.closest('button')) api('/api/window/drag');
    });
  }
  bindGallery(setBackdrop);
  for (const id of ['modrinth', 'curseforge']) {
    const input = $('#' + id);
    input.onchange = () => saveSetting({ [id]: input.checked }, renderSettingsFields);
  }
  $('#setGlass').onchange = e => saveSetting({ liquid_glass: e.target.checked });
  $('#setAutoUpdate').onchange = event => {
    const desired = event.target.checked;
    saveSetting({ auto_update: desired }, () => { event.target.checked = !desired; });
  };
  const fileInput = $('#skinFile');
  const install = $('#installSkin');
  const editor = $('#skinEditor');
  const send = $('#sendSkin');
  const slim = editor.querySelector('[value=slim]');
  let draft;
  let uploading = false;
  function resetSkin() {
    draft = null;
    editor.hidden = true;
    install.hidden = false;
    editor.reset();
  }
  $('#profileModal').addEventListener('close', resetSkin);
  $('#cancelSkin').onclick = () => { resetSkin(); install.focus(); };
  install.onclick = () => fileInput.click();
  fileInput.onchange = async () => {
    const file = fileInput.files[0];
    const uuid = state.auth.user?.minecraft_uuid;
    fileInput.value = '';
    if (!file || uploading) return;
    if (!/\.png$/i.test(file.name) || !file.size || file.size > 2 * 1024 * 1024) {
      toast('Выберите PNG до 2 МБ', '', 'error');
      return;
    }
    try {
      const header = new DataView(await file.slice(0, 24).arrayBuffer());
      const width = header.getUint32(16);
      const height = header.getUint32(20);
      if (header.getUint32(0) !== 0x89504e47 || header.getUint32(4) !== 0x0d0a1a0a ||
          ![64,128].includes(width) || ![width,width / 2].includes(height)) {
        throw new Error();
      }
      const image = new Image();
      image.src = URL.createObjectURL(file);
      try { await image.decode(); } finally { URL.revokeObjectURL(image.src); }
      if (!$('#profileModal').open || uuid !== state.auth.user?.minecraft_uuid) return;
      draft = { file, uuid, legacy: width !== height };
      slim.disabled = width !== height;
      $('#skinName').textContent = file.name + ' · ' + width + '×' + height;
      $('#skinHint').textContent = slim.disabled ? 'Для Slim нужен квадратный PNG.' : 'Скин можно менять раз в сутки.';
      install.hidden = true;
      editor.hidden = false;
      editor.querySelector(':checked').focus();
    } catch {
      toast('Проверьте PNG', 'Подойдут размеры 64×64, 64×32, 128×128 или 128×64.', 'error');
    }
  };
  editor.onsubmit = async event => {
    event.preventDefault();
    if (!draft || uploading) return;
    const { file, uuid } = draft;
    const variant = editor.querySelector(':checked').value;
    uploading = true;
    send.textContent = 'Загрузка…';
    for (const control of editor.elements) control.disabled = true;
    install.disabled = true;
    try {
      const png = await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result.split(',')[1]);
        reader.onerror = reject;
        reader.readAsDataURL(file);
      });
      const saved = await api('/api/player/skin', { method:'POST', body:{ png, variant, uuid } });
      resetSkin();
      await refreshState();
      toast('Скин установлен', saved.variant === 'slim' ? 'Модель Slim' : 'Модель Classic');
    } catch (error) {
      toast('Не удалось установить скин', error.message, 'error');
    } finally {
      uploading = false;
      send.textContent = 'Установить';
      for (const control of editor.elements) control.disabled = false;
      slim.disabled = draft?.legacy || false;
      install.disabled = false;
    }
  };
  for (const radio of $$('input[name="theme"], input[name="after_launch"]')) {
    radio.onchange = () => saveSetting({ [radio.name]: radio.value });
  }
  $('#playBtn').onclick = runGameAction;
  const profile = $('#profileModal');
  const settings = $('#settingsModal');
  $('#accountChip').onclick = () => openDialog(profile);
  $('#profileClose').onclick = () => closeDialog(profile);
  $('#profileSettings').onclick = async () => {
    await closeDialog(profile);
    $('#settingsBtn').click();
  };
  $('#settingsBtn').onclick = () => {
    updateSettingsFields();
    openDialog(settings);
  };
  const tabs = $$('#settingsTabs button');
  for (const tab of tabs) {
    tab.onclick = () => {
      selectTab(tabs, tab);
      for (const button of tabs) {
        document.getElementById(button.getAttribute('aria-controls')).hidden = button !== tab;
      }
    };
  }
  $('#settingsClose').onclick = () => closeDialog(settings);
  for (const dialog of [profile, settings]) {
    dialog.addEventListener('click', event => {
      if (event.target === dialog) closeDialog(dialog);
    });
    dialog.addEventListener('cancel', event => {
      event.preventDefault();
      closeDialog(dialog);
    });
  }

  $('#githubBtn').addEventListener('click', () => {
    api('/api/open-github').catch(error => toast('Не удалось открыть GitHub', error.message, 'error'));
  });
  for (const radio of $$('input[name="closeBehavior"]')) {
    radio.addEventListener('change', () => {
      if (radio.checked) saveSetting({ close_behavior: radio.value });
    });
  }
  $('#logoutBtn')?.addEventListener('click', logout);
  $('#updateCheckBtn')?.addEventListener('click', checkUpdate);
  $('#openFolderBtn')?.addEventListener('click', openPresetFolder);
  $('#updateBtn')?.addEventListener('click', () => {
    if (state.update?.available && state.update?.installer) installUpdate();
    else checkUpdate();
  });

  $('#minBtn')?.addEventListener('click', () => api('/api/window/minimize', { method: 'POST', body: {} }).catch(() => {}));
  $('#closeBtn')?.addEventListener('click', () => api('/api/window/close', { method: 'POST', body: {} }).catch(() => {}));
}

async function init() {
  bindEvents();
  window.lucide?.createIcons();
  await refreshState();
  if (state.booted && window.ipc) {
    const ready = () => document.fonts.ready.then(() => api('/api/window/ready'));
    if (document.readyState === 'complete') ready();
    else window.addEventListener('load', ready, { once: true });
  }
  if (!state.auth?.logged_in) {
    $('#loginNick')?.focus();
  }
  let scrollUntil = 0;
  document.addEventListener('scroll', () => { scrollUntil = performance.now() + 180; },
    { capture: true, passive: true });
  setInterval(() => {
    if (!document.hidden && performance.now() >= scrollUntil) refreshState();
  }, 1800);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) refreshState(); });
  setInterval(() => { if (!document.hidden) refreshServer(); }, 20000);
  setInterval(autoUpdate, 15 * 60 * 1000);
  setTimeout(autoUpdate, 2500);
  refreshServer();
  const initialNick = state.settings?.last_nickname;
  if (initialNick && $('#loginNick')) $('#loginNick').value = initialNick;
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', init);
} else {
  init();
}
