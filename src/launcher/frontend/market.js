import { $, $$, api, toast, selectTab } from './ui.js';
import { bindPanel } from './news.js';

let category = 'mod';
let items = [];
let busy = false;
let downloading;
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
  $('#presetInfo').textContent = loaders[current.loader] + ' · 1.21.11';
  $('#presetEdit').hidden = next.active === 'auto';
  $('#presetDelete').hidden = next.active === 'auto';
  const edition = $('#mainView .edition');
  edition.textContent = next.active === 'auto' ? 'Куда сегодня — домой или за горизонт?' : current.name+' · '+loaders[current.loader];
  for (const element of $$('.preset-tools > *, #presetOptions button, .preset-actions button, #presetForm button[type=submit], #marketRefresh'))
    element.disabled = running || saving || busy || Boolean(downloading);
}

async function changePreset(body) {
  if (running || busy || saving || downloading) return;
  saving = true;
  render();
  $('#presetInfo').textContent = 'Сохраняем…';
  try {
    const next = await api('/api/presets',{method:'POST',body});
    $('#presetForm').hidden = true;
    showPresets(next);
    if (body.action === 'delete') toast('Сборка удалена', 'Активная сборка — Athilia');
    if (body.action !== 'open') { items = []; await load(); }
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
  const button = $('#marketBtn');
  button.hidden = !data.auth.logged_in;
  if (button.hidden) close?.(false);
  running = Boolean(data.game_pid || data.launching);
  if (!saving) showPresets(data.presets);
  if (!busy && downloading && !data.downloading) load();
  if (!busy) downloading = data.downloading;
  button.classList.toggle('unread', Boolean(downloading));
  if (!$('#marketPanel').hidden && !saving) render();
}

let lastList;
function render() {
  showPresets(presets);
  const list = $('#marketList');
  const key = JSON.stringify([category, items, running, busy, saving, downloading, presets?.active]);
  if (key === lastList) return;
  lastList = key;
  list.replaceChildren();
  const shown = items.filter(item => !item.required && item.category === category);
  if (!shown.length) {
    const loader = presets?.items[presets.active].loader;
    list.textContent = busy ? 'Загружаем список…' :
      category === 'mod' && loader !== 'fabric' ? (loader === 'vanilla' ? 'В этой сборке моды отключены.' : 'Добавьте совместимые моды в папку mods этой сборки.') : 'В этом разделе пока пусто';
    return;
  }
  for (const item of shown) {
    const row = document.createElement('div');
    row.className = 'market-row';
    const name = document.createElement('div');
    name.textContent = item.name;
    const info = document.createElement('small');
    info.textContent = [item.version, (item.size / 1048576).toFixed(1) + ' МБ'].filter(Boolean).join(' · ');
    name.append(info);
    row.append(name);
    function action(text, key) {
      const button = document.createElement('button');
      button.disabled = busy || saving || running || Boolean(downloading);
      button.textContent = text;
      button.title = running ? 'Сначала закройте игру' : text;
      button.setAttribute('aria-label', text + ' — ' + item.name);
      button.onclick = () => load({ id: item.id, action: key });
      row.append(button);
      return button;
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

async function load(body = {}) {
  if (busy) return;
  busy = true;
  downloading = body.action === 'install' || body.action === 'enable' ? body.id : null;
  $('#marketBtn').classList.toggle('unread', Boolean(downloading));
  render();
  try {
    items = (await api('/api/market', { body })).items;
  } catch (error) {
    toast('Библиотека', error.message, 'error');
  } finally {
    busy = false;
    downloading = null;
    $('#marketBtn').classList.remove('unread');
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
  $('#presetFolder').onclick = () => changePreset({action:'open'});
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
    load();
  });
  $('#marketRefresh').onclick = () => load();
  for (const tab of $$('#marketTabs button')) {
    tab.onclick = () => {
      category = tab.dataset.type;
      selectTab($$('#marketTabs button'), tab);
      render();
    };
  }
}
