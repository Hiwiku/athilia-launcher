(() => {
  const block = event => event.preventDefault();
  const editable = target => target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
  for (const type of ['contextmenu', 'dragstart', 'drop', 'gesturestart']) {
    document.addEventListener(type, block, true);
  }
  for (const type of ['selectstart', 'copy', 'cut']) {
    document.addEventListener(type, e => { if (!editable(e.target)) block(e); }, true);
  }
  document.addEventListener('keydown', e => {
    if (['F5', 'F11', 'F12', 'ContextMenu'].includes(e.key)) return block(e);
    if (e.ctrlKey || e.metaKey) {
      if (editable(e.target) && ['KeyA','KeyC','KeyV','KeyX','KeyZ','KeyY','ArrowLeft','ArrowRight','Backspace','Delete'].includes(e.code)) return;
      block(e);
    }
  }, true);
  document.addEventListener('wheel', e => { if (e.ctrlKey || e.metaKey) block(e); }, { passive: false });
})();
