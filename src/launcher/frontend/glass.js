// The scene is a still photograph. Render only when a surface moves or changes
// size, so the launcher doesn't keep the GPU busy while Minecraft is running.
let stage;
let enabled = false;
let backdrop;
let frame = 0;
let initializing;
let previous;
let fade;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const sheets = 'dialog, #newsPanel, #marketPanel';
const controls = 'button, .radio-card, .switch input, #presetLoader label, #presetName, #updateBanner';

// Draw each popup separately against the same photo. Its canvas follows the
// popup's opacity and clipping, including in the native dialog top layer.
function drawSheets(time, scrolling = null) {
  const { gl, canvas, dpr } = stage;
  const source = canvas.getBoundingClientRect();
  for (const sheet of document.querySelectorAll(sheets)) {
    if (scrolling && sheet !== scrolling) continue;
    const r = sheet.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    const layer = sheet.querySelector('.sheet-glass');
    const x = Math.round((r.left - source.left) * dpr);
    const y = Math.round((r.top - source.top) * dpr);
    const w = Math.round(r.width * dpr), h = Math.round(r.height * dpr);
    if (layer.width !== w) layer.width = w;
    if (layer.height !== h) layer.height = h;
    gl.enable(gl.SCISSOR_TEST);
    try {
      gl.scissor(x, canvas.height - y - h, w, h);
      stage.composite(time, [sheet, ...sheet.querySelectorAll('[data-glass]')]);
      layer.getContext('2d', {alpha: false}).drawImage(canvas, x, y, w, h, 0, 0, w, h);
      // On scroll the photo texture is unchanged. Restore only the rectangle
      // we borrowed from the preserved drawing buffer.
      if (scrolling) stage.composite(time, stage.baseSurfaces());
    } finally {
      gl.disable(gl.SCISSOR_TEST);
    }
  }
}

// Keep the previous composited frame on the GPU while the new photo is drawn once.
function crossfade() {
  if (!enabled || reduced.matches || !document.body.classList.contains('refracting')) return;
  const canvas = stage.canvas;
  const snapshot = document.createElement('canvas');
  snapshot.className = 'gl scene-fade';
  snapshot.width = canvas.width;
  snapshot.height = canvas.height;
  const ctx = snapshot.getContext('2d', {alpha: false});
  ctx.drawImage(canvas, 0, 0);
  if (previous) {
    ctx.globalAlpha = Number(getComputedStyle(previous).opacity);
    ctx.drawImage(previous, 0, 0);
  }
  fade?.cancel();
  previous?.remove();
  canvas.after(snapshot);
  previous = snapshot;
  fade = snapshot.animate([{ opacity: 1 }, { opacity: 0 }], {
    duration: 540, easing: 'cubic-bezier(.33,0,.2,1)', fill: 'forwards',
  });
  fade.onfinish = () => {
    snapshot.remove();
    if (previous === snapshot) previous = null;
  };
}

let scrollSheet;
function invalidate(event) {
  if (!enabled || !stage) return;
  const sheet = event?.type === 'scroll' ? event.target.closest?.(sheets) : null;
  if (frame) {
    if (sheet !== scrollSheet) scrollSheet = null;
    return;
  }
  scrollSheet = sheet;
  frame = requestAnimationFrame(() => {
    frame = 0;
    if (!enabled || !stage.gl || !backdrop?.naturalWidth || document.hidden) return;
    stage.visible = true;
    try {
      if (scrollSheet && stage.imgDone && document.body.classList.contains('refracting')) {
        drawSheets(0, scrollSheet);
      } else {
        stage.render(0);
      }
      const gl = stage.gl;
      const valid = stage.src && stage.imgDone && !gl.isContextLost()
        && gl.drawingBufferWidth && gl.drawingBufferHeight && gl.getError() === gl.NO_ERROR;
      document.body.classList.toggle('refracting', Boolean(valid));
    } catch (error) {
      console.warn('Liquid Glass:', error);
      document.body.classList.remove('refracting');
    }
  });
}

export function setBackdrop(image) {
  backdrop = image;
  if (!image.naturalWidth) {
    image.addEventListener('load', () => {
      if (backdrop === image) setBackdrop(image);
    }, { once: true });
    return;
  }
  if (!stage) return;
  if (stage.src && stage.src !== image) crossfade();
  stage.src = image;
  stage.imgDone = false;
  invalidate();
}

async function initialize() {
  const { GlassStage } = await import('./assets/liquid-glass.js');
  // Procedural text / code scenes aren't used. Supply tiny placeholder textures.
  const blank = document.createElement('canvas');
  blank.width = blank.height = 1;
  stage = new GlassStage(document.body, blank, blank);
  for (const sheet of document.querySelectorAll(sheets)) {
    Object.assign(sheet.dataset, {glass:'panel', refract:24, bezel:18, frost:1.55});
    const layer = document.createElement('canvas');
    layer.className = 'sheet-glass';
    layer.setAttribute('aria-hidden', 'true');
    sheet.prepend(layer);
  }
  stage.baseSurfaces = () => document.querySelectorAll('header [data-glass], main [data-glass], footer [data-glass]');
  stage.drawLayers = drawSheets;
  stage.clipFor = el => el.closest('.modal-body, .news-list, #savedLogins, #presetOptions, #presetForm, main')?.getBoundingClientRect();
  const observer = new ResizeObserver(invalidate);
  function register(el) {
    if (!el.dataset.glass) {
      const nested = el.closest(`${sheets}, .titlebar-actions, .input-wrap, #savedLogins`);
      Object.assign(el.dataset, nested
        ? { glass: 'lens', refract: 10, bezel: 12, mag: 1 }
        : { glass: 'panel', refract: 19, bezel: 15 });
    }
    if (el.matches('.input-wrap')) el.dataset.frost = '.25';
    observer.observe(el);
  }
  for (const el of document.querySelectorAll(`[data-glass], ${controls}`)) register(el);
  new MutationObserver(records => {
    for (const record of records) {
      for (const node of record.addedNodes) {
        if (node.nodeType !== 1) continue;
        if (node.matches(controls)) register(node);
        node.querySelectorAll(controls).forEach(register);
      }
      if (record.type === 'attributes') {
        if (record.oldValue !== record.target.getAttribute(record.attributeName)) invalidate();
      } else if (record.target.closest(sheets)?.getClientRects().length) {
        invalidate();
      }
    }
  }).observe(document.body, {subtree:true, childList:true, attributeFilter:['open','hidden'], attributeOldValue:true});
  if (!stage.gl) return;
  stage.staticCanvas = true;
  Object.assign(stage.params, { disp: .15, shadow: .065, spec: .78, refract: 2.55, bezel: .57, tint: 0 });
  for (const element of document.querySelectorAll('body, main, .auth-form')) observer.observe(element);
  document.addEventListener('scroll', invalidate, {capture:true, passive:true});
  document.addEventListener('visibilitychange', invalidate);
  stage.canvas.addEventListener('webglcontextlost', event => {
    event.preventDefault();
    document.body.classList.remove('refracting');
  });
  stage.canvas.addEventListener('webglcontextrestored', () => {
    if (backdrop) setBackdrop(backdrop);
  });
  window.addEventListener('pageshow', invalidate);
  window.addEventListener('focus', invalidate);
  if (backdrop) setBackdrop(backdrop);
}

export function setGlass(value) {
  if (enabled === value) return;
  enabled = value;
  document.body.classList.toggle('glass', enabled);
  if (!enabled) {
    fade?.cancel();
    previous?.remove();
    previous = null;
    document.body.classList.remove('refracting');
    return;
  }
  initializing ??= initialize().catch(() => document.body.classList.add('no-gl'));
  invalidate();
}
