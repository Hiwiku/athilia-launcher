export function launchAction({ client = {}, server, auth, busy, launching, needsDownload, gamePid }) {
  if (busy === 'stopping') return { label: 'Останавливаем…' };
  if (gamePid) return { label: 'Остановить', action: 'stop' };
  if (busy === 'launching' || launching) return { label: 'Запускаем…' };
  if (busy === 'installing' || client.in_progress) {
    const progress = client.in_progress && client.max > 0
      ? Math.min(100, Math.max(0, Math.round(100 * (client.progress || 0) / client.max)))
      : null;
    return {
      label: progress === null ? 'Установка…' : `Установка · ${progress}%`,
      progress,
    };
  }
  if (!client.installed) {
    return { label: 'Установить игру', action: 'install', note: client.error || 'Minecraft и Fabric' };
  }
  if (auth?.maintenance?.enabled) {
    return { label: 'Технические работы', note: auth.maintenance.message };
  }
  if (server?.denied) return { label: 'Вход недоступен', note: server.denied };
  if (server?.online === false) return { label: 'Сервер недоступен', note: 'Проверяем каждые 20 секунд' };
  if (needsDownload) {
    return { label: 'Скачать и играть', action: 'download', note: 'Для игры нужны дополнительные файлы.' };
  }
  return { label: 'Запустить', action: 'launch' };
}
