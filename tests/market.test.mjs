import test from 'node:test';
import assert from 'node:assert/strict';

function element() {
  const classes = new Set();
  return {
    children: [], classes,
    classList: {
      contains: key => classes.has(key),
      toggle: (key, on) => on ? classes.add(key) : classes.delete(key),
      remove: key => classes.delete(key),
    },
    append(item) { this.children.push(item); },
    replaceChildren(...items) { this.children = items; },
    setAttribute() {}, addEventListener() {}, focus() {},
    animate() { return { play() { this.onfinish(); }, cancel() {} }; },
  };
}

test('market retains the download badge while closed and resets after completion', async () => {
  const button = element(), panel = element(), list = element();
  panel.hidden = true;
  const tabs = ['mod', 'resourcepack', 'shader'].map(type => ({ ...element(), dataset: { type } }));
  const nodes = { '#marketBtn': button, '#marketPanel': panel, '#marketRefresh': element(), '#marketList': list };
  global.document = {
    querySelector: key => nodes[key] ??= element(), querySelectorAll: key =>
      key.includes('#marketQuery') ? [...tabs, nodes['#marketQuery'] ??= element()] : tabs,
    createElement: element, addEventListener() {}, body: element(),
  };
  global.matchMedia = () => ({ matches: true });
  global.getComputedStyle = () => ({ getPropertyValue: () => 'linear' });
  let request;
  global.window = { ipc: { postMessage: value => { request = JSON.parse(value); } } };
  const { bindMarket, marketState, marketSources } = await import('../src/launcher/frontend/market.js');
  const items = tabs.map(({ dataset: { type } }) => ({ id: type, category: type, name: type, size: 10 }));
  items.push({ ...items[0], required: true });
  const reply = async (extra = {}) => {
    window.athiliaReply(request[0], true, { items, warnings: [], has_more: false, ...extra });
    await new Promise(resolve => setImmediate(resolve));
  };
  bindMarket();
  marketSources({});
  assert.equal(nodes['#marketSources'].hidden, true);
  marketSources({modrinth:false, curseforge:false});
  assert.equal(nodes['#marketSources'].hidden, false);
  marketSources({modrinth:false, curseforge:true});
  assert.equal(nodes['#marketSources'].hidden, true);
  marketState({ auth: { logged_in: true } });
  button.onclick();
  const query = {category:'mod', q:'', offset:0, limit:20};
  assert.deepEqual(request.slice(1), ['/api/market', query]);
  await reply();
  assert.equal(list.children.length, 2);
  assert.equal(list.children[1].children.length, 1);
  assert.match(list.children[1].children[0].children[0].textContent, /Установлено/);
  marketState({auth:{logged_in:true}, game_pid:42});
  assert.equal(list.children[0].children[1].disabled,true);
  for (const tab of [tabs[1],tabs[2]]) {
    tab.onclick();
    await reply();
    assert.equal(list.children[0].children[1].disabled,false);
  }
  marketState({auth:{logged_in:true}});
  tabs[0].onclick();
  await reply();
  nodes['#marketQuery'].value = ' sodium ';
  nodes['#marketSearch'].onsubmit({preventDefault() {}});
  assert.deepEqual(request[2], {...query,q:'sodium'});
  await reply({has_more:true, warnings:['Ошибка Modrinth'], items:[{...items[0],enabled:false,source:'curseforge'}]});
  assert.equal(list.children[0].textContent, 'Ошибка Modrinth');
  assert.match(list.children[1].children[0].children[0].textContent,/CurseForge · Выключено/);
  nodes['#marketNext'].onclick();
  assert.deepEqual(request[2], {...query,q:'sodium',offset:20});
  await reply();
  assert.equal(nodes['#marketNext'].disabled,true);
  nodes['#marketPrev'].onclick();
  assert.deepEqual(request[2], {...query,q:'sodium'});
  await reply();
  tabs[1].onclick();
  assert.deepEqual(request[2], {...query,category:'resourcepack'});
  await reply();
  const operation = list.children[0].children[1].onclick();
  assert.deepEqual(request[2], { ...query, category:'resourcepack', id: 'resourcepack', action: 'install' });
  const installRequest = request;
  assert.equal(nodes['#marketQuery'].disabled, false);
  tabs[0].onclick();
  const stale = request;
  nodes['#marketQuery'].value = 'iris';
  nodes['#marketSearch'].onsubmit({preventDefault() {}});
  assert.deepEqual(request[2], {...query,q:'iris'});
  await reply({items:[{...items[0],name:'Iris'}]});
  window.athiliaReply(stale[0], true, {items:[]});
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(list.children[0].children[0].textContent,'Iris');
  nodes['#marketInstalled'].onclick();
  assert.deepEqual(request[2], {...query,installed:true});
  await reply({items:[{...items[0],name:'Login',required:true,enabled:true}]});
  assert.equal(list.children[0].children.length,1);
  nodes['#marketInstalled'].onclick();
  await reply();
  button.onclick();
  assert.ok(panel.hidden);
  assert.ok(button.classes.has('unread'));
  window.athiliaReply(installRequest[0],true,{items:[]});
  await operation;
  assert.ok(!button.classes.has('unread'));
  const presets = {active:"auto", items:{auto:{loader:"fabric"}, family:{name:"Семья",loader:"forge"}}};
  const snapshot = {auth:{logged_in:true}, presets};
  marketState(snapshot);
  assert.equal(nodes['#presetDelete'].hidden, true);
  const option = nodes["#presetOptions"].children[1];
  marketState(snapshot);
  assert.equal(nodes["#presetOptions"].children[1], option);
  option.onclick();
  assert.deepEqual(request[2], {action:"select", id:"family"});
  window.athiliaReply(request[0], true, {...presets, active:"family"});
  await new Promise(resolve => setImmediate(resolve));
  await reply();
  assert.equal(nodes["#presetChoice span"].textContent, "Семья");
  assert.equal(nodes['#presetDelete'].hidden, false);
  nodes['#presetFolder'].onclick();
  assert.deepEqual(request.slice(1), ['/api/open-folder',{}]);
  await reply();
  const form = nodes['#presetForm'];
  form.reset = () => {};
  form.dataset = {};
  nodes['#presetDelete'].onclick();
  assert.match(nodes['#presetTitle'].textContent, /Семья/);
  assert.equal(nodes['#presetName'].disabled, true);
  assert.equal(nodes['#presetWarning'].hidden, false);
  nodes['#presetCancel'].onclick();
  assert.equal(form.hidden, true);
  marketState({ auth: { logged_in: false } });
  assert.equal(button.hidden, true);
});
