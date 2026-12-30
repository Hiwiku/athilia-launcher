import { $, $$, api, toast, selectTab } from './ui.js';
import { bindPanel } from './news.js';

let category = 'mod';
const limit = 20;
let q = '', offset = 0, hasMore = false, warnings = [];
export function marketSources(settings) {
  $('#marketSources').hidden = settings.modrinth !== false || Boolean(settings.curseforge);
}

function resetCatalog() {
  q = $('#marketQuery').value = '';
  offset = 0;
  items = [];
  warnings = [];
  hasMore = false;
  return load();
}
let items = [];
let busy = false;
let downloading;
let installed = false, requestId = 0, pendingItem = null;
let changeNumber = 0;
const updates = new Map();
let running;
let close;
let presets;
let saving = false;
let editingId;
const loaders = {fabric:'Fabric',quilt:'Quilt',forge:'Forge',neoforge:'NeoForge',vanilla:'Vanilla'};

function showPicker(open) {
  $('#presetOptions').hidden = !open;
  $('#presetChoice').setAttribute('aria-expanded', String(open));
  if (open) {
    $('#presetForm').hidden = true;
    $('#presetOptions [aria-pressed=true]')?.focus();
  }
}

function showPresets(next) {
  if (!next) return;
  if (JSON.stringify(next) !== JSON.stringify(presets)) {
    const options = Object.entries(next.items).map(([id, item]) => {
      const button = document.createElement('button');
      const active = id === next.active;
      const name = id === 'auto' ? 'Athilia · автоматически' : item.name;
      if (active) $('#presetChoice span').textContent = name;
      button.textContent = name;
      const detail = document.createElement('small');
      detail.textContent = loaders[item.loader];
      button.append(detail);
      button.setAttribute('aria-pressed', String(active));
      button.onclick = () => {
        showPicker(false);
        if (!active) changePreset({action:'select',id});
        else $('#presetChoice').focus();
      };
      return button;
    });
    $('#presetOptions').replaceChildren(...options);
  }
  presets = next;
  const current = next.items[next.active];
  $('#openFolderBtn span').textContent = `Папка: ${current.name}`;
  $('#openFolderBtn').title = `Открыть папку сборки «${current.name}»`;
  $('#presetInfo').textContent = loaders[current.loader] + ' · 1.21.11';
  $('#presetEdit').hidden = next.active === 'auto';
  $('#presetDelete').hidden = next.active === 'auto';
  const edition = $('#mainView .edition');
  edition.textContent = next.active === 'auto' ? 'Куда сегодня — домой или за горизонт?' : current.name+' · '+loaders[current.loader];
  for (const element of $$('.preset-tools > *, #presetOptions button, .preset-actions button, #presetForm button[type=submit], #marketRefresh'))
    element.disabled = running || saving || busy || Boolean(downloading);
  $('#presetFolder').disabled = saving;
}

export async function openPresetFolder() {
  if (saving) return;
  try {
    await api('/api/open-folder', {method:'POST', body:{}});
  } catch (error) {
    toast('Не удалось открыть папку', error.message, 'error');
  }
}

async function changePreset(body) {
  if (running || busy || saving || downloading) return;
  saving = true;
  render();
  $('#presetInfo').textContent = 'Сохраняем…';
  try {
    const next = await api('/api/presets',{method:'POST',body});
    $('#presetForm').hidden = true;
    saving = false;
    showPresets(next);
    if (body.action === 'delete') toast('Сборка удалена', 'Активная сборка — Athilia');
    await resetCatalog();
  } catch (e) { toast('Сборка',e.message,'error'); }
  finally {
    saving = false;
    render();
    if (!$('#marketPanel').hidden && $('#presetForm').hidden) $('#presetChoice').focus();
  }
}

function editPreset(action) {
  showPicker(false);
  const form = $('#presetForm');
  editingId = presets.active;
  const deleting = action === 'delete';
  const name = presets.items[editingId].name;
  $('#presetTitle').textContent = deleting ? `Удалить сборку «${name}»?` :
    action === 'create' ? 'Новая сборка' : 'Переименовать сборку';
  $('#presetSubmit').textContent = deleting ? 'Удалить' : action === 'create' ? 'Создать и выбрать' : 'Сохранить';
  $('#presetWarning').hidden = !deleting;
  $('label[for=presetName]').hidden = deleting;
  $('#presetName').hidden = $('#presetName').disabled = deleting;
  form.reset();
  form.dataset.action = action;
  form.hidden = false;
  $('#presetLoader').hidden = action !== 'create';
  $('#presetName').value = action === 'rename' ? presets.items[presets.active].name : '';
  if (deleting) $('#presetCancel').focus();
  else $('#presetName').select();
}


export function marketState(data) {
  if (data.settings) marketSources(data.settings);
  const button = $('#marketBtn');
  button.hidden = !data.auth.logged_in;
  if (button.hidden) close?.(false);
  running = Boolean(data.game_pid || data.launching);
  if (!saving) showPresets(data.presets);
  downloading = pendingItem?.id ?? data.downloading;
  const transfer = data.transfer;
  if (pendingItem && transfer?.size && data.downloading === pendingItem.id) {
    const percent = Math.floor(100 * transfer.done / transfer.size);
    $('#marketTransfer').textContent = `${percent === 100 ? 'Проверка' : percent + '%'} · ${pendingItem.name}`;
  }
  button.classList.toggle('unread', Boolean(downloading));
  if (!$('#marketPanel').hidden && !saving) render();
}

let lastList;
function render() {
  showPresets(presets);
  const list = $('#marketList');
  const locked = saving;
  for (const control of $$('#marketTabs button, #marketSearch button, #marketQuery')) control.disabled = locked;
  $('#marketPages').hidden = !offset && !hasMore;
  $('#marketPrev').disabled = locked || busy || !offset;
  $('#marketNext').disabled = locked || busy || !hasMore;
  $('#marketPage').textContent = `Страница ${offset / limit + 1}`;
  const key = JSON.stringify([category, installed, q, offset, warnings, items, running, busy, saving, downloading, presets?.active]);
  if (key === lastList) return;
  lastList = key;
  list.replaceChildren();
  function message(text) {
    const p = document.createElement('p');
    p.textContent = text;
    list.append(p);
  }
  for (const warning of warnings) {
    const [source, reason] = warning.split(': ');
    const label = {modrinth:'Modrinth', curseforge:'CurseForge'}[source];
    if (label && reason === 'unavailable') message(`${label} сейчас недоступен.`);
    else if (label && reason === 'some files unavailable') message(`${label}: часть файлов недоступна для этой сборки.`);
    else message(warning);
  }
  const shown = items.filter(item => item.category === category);
  if (!shown.length) {
    const loader = presets?.items[presets.active].loader;
    message(busy ? 'Загружаем список…' :
      category === 'mod' && loader === 'vanilla' ? 'В этой сборке моды отключены.' :
      q ? 'Ничего не найдено' : installed ? 'В этом разделе ничего не установлено' : 'В этом разделе пока пусто');
    return;
  }
  for (const item of shown) {
    const row = document.createElement('div');
    row.className = 'market-row';
    const name = document.createElement('div');
    name.textContent = item.name;
    const info = document.createElement('small');
    const source = item.source === 'modrinth' ? 'Modrinth' : item.source === 'curseforge' ? 'CurseForge' : item.source;
    const status = item.local ? 'Добавлено вручную' : item.required ? 'Установлено' :
      item.enabled === false ? 'Выключено' : item.enabled === true ? 'Установлено' : '';
    info.textContent = [source, status, item.version,
      item.size > 0 && (item.size / 1048576).toFixed(1) + ' МБ'].filter(Boolean).join(' · ');
    name.append(info);
    row.append(name);
    function action(text, key) {
      const button = document.createElement('button');
      const needsRestart = running && item.category === 'mod';
      button.disabled = busy || saving || needsRestart || Boolean(downloading);
      button.textContent = text;
      button.title = needsRestart ? 'Для изменения модов закройте игру' : text;
      button.setAttribute('aria-label', text + ' — ' + item.name);
      button.onclick = () => changeItem(item, key);
      row.append(button);
      return button;
    }
    if (item.local || item.required) {
      if (item.required) row.title = 'Нужен для работы сборки';
      list.append(row);
      continue;
    }
    if (item.id === downloading) action('Загрузка…');
    else if (item.enabled == null) action('Установить', 'install');
    else {
      action(item.enabled ? 'Выключить' : 'Включить', item.enabled ? 'disable' : 'enable');
      const remove = action('Удалить', 'remove');
      remove.innerHTML = '<i data-lucide="trash-2"></i>';
    }
    list.append(row);
  }
  window.lucide?.createIcons({ root: list });
}

async function changeItem(item, action) {
  if (pendingItem || downloading || (running && item.category === 'mod') || saving || !action) return;
  pendingItem = item;
  downloading = item.id;
  $('#marketTransfer').textContent = `${action === 'install' ? 'Загрузка' : 'Обновление'} · ${item.name}`;
  $('#marketBtn').classList.toggle('unread', true);
  render();
  try {
    await api('/api/market', {method:'POST', body:{category:item.category,q,offset,limit,id:item.id,action}});
    const enabled = action === 'remove' ? null : action !== 'disable';
    updates.set(item.id, {number:++changeNumber, enabled});
    items = items.map(row => row.id === item.id ? {...row, enabled} : row);
    if (installed) await load();
  } catch (error) {
    toast('Библиотека', error.message, 'error');
  } finally {
    pendingItem = downloading = null;
    $('#marketTransfer').textContent = '';
    $('#marketBtn').classList.remove('unread');
    render();
  }
}

async function load(body = {}, query = q, start = offset) {
  const request = ++requestId;
  const revision = changeNumber;
  busy = true;
  items = [];
  warnings = [];
  q = query;
  offset = start;
  render();
  try {
    const result = await api('/api/market', {
      method: 'POST', body: { category, q: query, offset: start, limit, ...(installed && {installed:true}), ...body },
    });
    if (request !== requestId) return;
    items = result.items.map(item => {
      const change = updates.get(item.id);
      return change?.number > revision ? {...item, enabled:change.enabled} : item;
    });
    updates.clear();
    warnings = result.warnings ?? [];
    hasMore = result.has_more;
    q = query;
    offset = start;
    if (!body.action) $('#marketList').scrollTop = 0;
  } catch (error) {
    if (request === requestId) toast('Библиотека', error.message, 'error');
  } finally {
    if (request !== requestId) return;
    busy = false;
    render();
  }
}

export function bindMarket() {
  const choice = $('#presetChoice');
  choice.onclick = () => showPicker($('#presetOptions').hidden);
  $('#marketPanel').addEventListener('keydown', event => {
    const options = $('#presetOptions');
    if (event.key === 'Escape' && (!options.hidden || !$('#presetForm').hidden)) {
      event.stopPropagation();
      showPicker(false);
      $('#presetForm').hidden = true;
      choice.focus();
    } else if (!options.hidden && ['ArrowDown','ArrowUp'].includes(event.key)) {
      event.preventDefault();
      const buttons = $$('#presetOptions button');
      const step = event.key === 'ArrowDown' ? 1 : -1;
      buttons[(buttons.indexOf(document.activeElement) + step + buttons.length) % buttons.length]?.focus();
    }
  });
  $('#marketPanel').addEventListener('click', event => {
    if (!event.target.closest('#presetChoice, #presetOptions')) showPicker(false);
  });
  $('#presetEdit').onclick = () => editPreset('rename');
  $('#presetDelete').onclick = () => editPreset('delete');
  $('#presetNew').onclick = () => editPreset('create');
  $('#presetFolder').onclick = openPresetFolder;
  $('#presetCancel').onclick = () => { $('#presetForm').hidden = true; choice.focus(); };
  $('#presetForm').onsubmit = e => {
    e.preventDefault();
    const action = e.target.dataset.action;
    if (editingId !== presets.active) return $('#presetCancel').click();
    changePreset({action,id:editingId,name:$('#presetName').value.trim(),loader:$('#presetLoader :checked').value});
  };
  close = bindPanel($('#marketBtn'), $('#marketPanel'), () => {
    showPicker(false);
    $('#presetForm').hidden = true;
    if (!busy) resetCatalog();
  });
  $('#marketSources').onclick = () => {
    close(false);
    $('#settingsTabs [aria-controls="sources"]').click();
    $('#settingsBtn').click();
  };
  $('#marketSearch').onsubmit = event => {
    event.preventDefault();
    return load({}, $('#marketQuery').value.trim(), 0);
  };
  $('#marketQuery').oninput = event => {
    if (!event.target.value && q) load({}, '', 0);
  };
  $('#marketPrev').onclick = () => load({}, q, offset - limit);
  $('#marketNext').onclick = () => load({}, q, offset + limit);
  $('#marketRefresh').onclick = () => load();
  $('#marketInstalled').onclick = () => {
    installed = !installed;
    $('#marketInstalled').setAttribute('aria-pressed', String(installed));
    resetCatalog();
  };
  for (const tab of $$('#marketTabs button')) {
    tab.onclick = () => {
      category = tab.dataset.type;
      selectTab($$('#marketTabs button'), tab);
      resetCatalog();
    };
  }
}
