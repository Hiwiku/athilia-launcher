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
    querySelector: key => nodes[key] ??= element(), querySelectorAll: () => tabs,
    createElement: element, addEventListener() {}, body: element(),
  };
  global.matchMedia = () => ({ matches: true });
  global.getComputedStyle = () => ({ getPropertyValue: () => 'linear' });
  let request;
  global.window = { ipc: { postMessage: value => { request = JSON.parse(value); } } };
  const { bindMarket, marketState } = await import('../src/launcher/frontend/market.js');
  const items = tabs.map(({ dataset: { type } }) => ({ id: type, category: type, name: type, size: 10 }));
  items.push({ ...items[0], required: true });
  const reply = async () => {
    window.athiliaReply(request[0], true, { items });
    await new Promise(resolve => setImmediate(resolve));
  };
  bindMarket();
  marketState({ auth: { logged_in: true } });
  button.onclick();
  await reply();
  assert.equal(list.children.length, 1);
  tabs[1].onclick();
  const operation = list.children[0].children[1].onclick();
  assert.deepEqual(request[2], { id: 'resourcepack', action: 'install' });
  button.onclick();
  assert.ok(panel.hidden);
  assert.ok(button.classes.has('unread'));
  await reply();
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
