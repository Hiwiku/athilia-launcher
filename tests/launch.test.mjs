import test from 'node:test';
import assert from 'node:assert/strict';
import { launchAction } from '../src/launcher/frontend/launch.js';

const ready = { client: { installed: true } };

test('a running session always offers stop, even during maintenance', () => {
  const session = { gamePid: 123, auth: { maintenance: { enabled: true } } };
  assert.equal(launchAction(session).action, 'stop');
  assert.equal(launchAction({ ...session, busy: 'stopping' }).action, undefined);
  assert.equal(launchAction({ ...ready, gamePid: null }).action, 'launch');
});

test('background checks do not replace the play button', () => {
  for (const guard of [{ running: true }, { report: { ok: false } }, undefined]) {
    assert.equal(launchAction({ ...ready, guard }).action, 'launch');
  }
});

test('missing files require a separate download action', () => {
  assert.equal(launchAction({ client: {} }).action, 'install');
  assert.equal(launchAction({ ...ready, needsDownload: true }).action, 'download');
});

test('prevent duplicate launches and respect maintenance', () => {
  for (const blocking of [{ launching: true }, { busy: 'launching' }, { busy: 'installing' },
    { auth: { maintenance: { enabled: true } } }]) {
    assert.equal(launchAction({ ...ready, ...blocking }).action, undefined);
  }
});

test('show determinate progress only with a known total', () => {
  const installing = { in_progress: true, progress: 5 };
  assert.equal(launchAction({ client: installing }).progress, null);
  assert.equal(launchAction({ client: { ...installing, max: 10 } }).progress, 50);
  assert.equal(launchAction({ client: { ...installing, max: 3 } }).progress, 100);
});
