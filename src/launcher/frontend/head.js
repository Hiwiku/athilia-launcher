import { $, api } from './ui.js';

let current = null;
let retryAt = 0;

export async function renderHead(user) {
  const key = user && JSON.stringify([user.minecraft_nickname, user.minecraft_uuid, user.skin_id, user.skin_url, user.skin]);
  if (current === key && (!user || Date.now() < retryAt)) return;
  const changed = current !== key;
  current = key;
  retryAt = Date.now() + 300000;
  const avatars = [$('#accountAvatar'), $('#settingsAvatar')];
  if (changed) for (const avatar of avatars) avatar.src = '/frontend/assets/img/player.svg';
  if (!user || !(user.skin_url || user.skin || user.minecraft_uuid)) return;
  try {
    const { image } = await api('/api/player/head');
    if (key !== current) return;
    if (!image) throw Error('Нет изображения');
    let source = image;
    if (window.ipc) {
      const skin = new Image();
      skin.src = image;
      await skin.decode();
      if (key !== current) return;
      const canvas = document.createElement('canvas');
      const scale = skin.width / 64;
      canvas.width = canvas.height = 8 * scale;
      const context = canvas.getContext('2d');
      for (const x of [8, 40]) {
        context.drawImage(skin, x * scale, 8 * scale, canvas.width, canvas.height, 0, 0, canvas.width, canvas.height);
      }
      source = canvas.toDataURL();
    }
    for (const avatar of avatars) avatar.src = source;
  } catch {
    if (key === current) retryAt = Date.now() + 30000;
  }
}
