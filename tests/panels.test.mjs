import test from 'node:test';
import assert from 'node:assert/strict';

global.window = {};
global.document = { body: { classList: { contains: () => true } }, addEventListener() {} };
global.getComputedStyle = () => ({ opacity: '.4', transform: 'none', getPropertyValue: () => 'ease' });
global.matchMedia = () => ({ matches: false });
const { bindPanel } = await import('../src/launcher/frontend/news.js');

test('rapidly reopening glass keeps the panel visible and resumes from current opacity', () => {
  const animations = [];
  const panel = {
    hidden: true,
    animate(frames) {
      const motion = { frames, cancel() { this.cancelled = true; } };
      animations.push(motion);
      return motion;
    },
  };
  const button = { setAttribute(key, value) { this[key] = value; } };
  let renders = 0;
  const show = bindPanel(button, panel, () => renders++);
  show(true);
  show(false);
  show(true);
  assert.equal(animations[0].cancelled, true);
  assert.equal(animations[1].cancelled, true);
  assert.deepEqual(animations[2].frames[0], { opacity: '.4', transform: 'none' });
  animations[1].onfinish();
  animations[2].onfinish();
  assert.equal(panel.hidden, false);
  assert.equal(panel.inert, false);
  assert.equal(button['aria-expanded'], 'true');
  assert.equal(renders, 1);
  show(false);
  animations[3].onfinish();
  assert.equal(panel.hidden, true);
  assert.equal(panel.inert, true);
});
