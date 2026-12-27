import { $, api } from './ui.js';

export function bindAuth(refreshState) {
  const state = { busy: null, twofa: null };
  $('#loginForm')?.addEventListener('submit', submitLogin);
  $('#togglePass')?.addEventListener('click', () => {
    const input = $('#loginPass');
    if (!input) return;
    const show = input.type === 'password';
    input.type = show ? 'text' : 'password';
    const button = $('#togglePass');
    if (button) {
      button.innerHTML = `<i data-lucide="${show ? 'eye-off' : 'eye'}" aria-hidden="true"></i>`;
      button.setAttribute('aria-label', show ? 'Скрыть пароль' : 'Показать пароль');
      button.title = show ? 'Скрыть пароль' : 'Показать пароль';
      window.lucide?.createIcons();
    }
  });
  $('#twofaCancel')?.addEventListener('click', () => {
    stopTwofa();
    if (window.ipc) api('/api/auth/cancel').catch(() => {});
  });

  function showAuthError(message) {
    const box = $('#loginError');
    if (!box) return;
    box.textContent = message || '';
    box.hidden = !message;
  }

  function setLoginBusy(busy) {
    const button = $('#loginSubmit');
    const spinner = $('#loginSpinner');
    const label = $('#loginSubmitText');
    if (!button || !spinner || !label) return;
    button.disabled = busy;
    spinner.hidden = !busy;
    label.textContent = busy ? 'Проверяем…' : 'Войти';
  }

  function stopTwofa(reason = '') {
    if (state.twofa) {
      clearTimeout(state.twofa.poller);
      clearTimeout(state.twofa.timer);
      state.twofa = null;
    }
    const panel = $('#twofaPanel');
    const form = $('#loginForm');
    if (panel) panel.hidden = true;
    if (form) form.hidden = false;
    const head = $('#authHead');
    if (head) head.hidden = false;
    if (reason) showAuthError(reason);
  }

  function startTwofa(challenge, ttl) {
    stopTwofa();
    const panel = $('#twofaPanel');
    const form = $('#loginForm');
    const code = $('#twofaCode');
    const status = $('#twofaStatus');
    if (panel) panel.hidden = false;
    if (form) form.hidden = true;
    const head = $('#authHead');
    if (head) head.hidden = true;
    if (code) code.textContent = String(challenge).slice(0, 6).toUpperCase();
    if (status) status.textContent = 'Ждём подтверждения в Telegram…';
    showAuthError('');
    const deadline = Date.now() + (Number(ttl) || 90) * 1000;
    const ctx = { challenge, poller: null, timer: null };
    state.twofa = ctx;

    const poll = async () => {
      if (state.twofa !== ctx) return;
      try {
        const result = await api('/api/auth/poll', { method: 'POST', body: { challenge } });
        if (state.twofa !== ctx) return;
        if (result.status === 'approved') {
          stopTwofa();
          await refreshState();
          return;
        }
        if (result.status === 'denied') {
          stopTwofa('Вход отклонён в Telegram. Попробуйте снова.');
          return;
        }
        if (status) status.textContent = 'Ждём подтверждения в Telegram…';
      } catch (error) {
        if (state.twofa !== ctx) return;
        if (error.status === 404) {
          stopTwofa('Запрос устарел. Войдите ещё раз.');
        } else if (error.status === 429) {
          if (status) status.textContent = 'Слишком часто. Подождите немного…';
        } else if (['network', 'local_network'].includes(error.code)) {
          if (status) status.textContent = 'Нет связи с сервером, пробуем снова…';
        } else {
          stopTwofa(error.message);
        }
      }
      if (state.twofa === ctx) ctx.poller = setTimeout(poll, 1500);
    };
    poll();
    ctx.timer = setTimeout(() => {
      if (state.twofa && state.twofa.challenge === challenge) {
        stopTwofa('Время подтверждения истекло. Войдите ещё раз.');
      }
    }, Math.max(1000, deadline - Date.now()));
  }

  async function submitLogin(event) {
    event.preventDefault();
    if (state.busy === 'login') return;
    const nickname = $('#loginNick').value.trim();
    const password = $('#loginPass').value;
    if (!/^[A-Za-z0-9_]{3,16}$/.test(nickname)) {
      showAuthError('Никнейм: 3–16 символов, латиница, цифры и «_».');
      $('#loginNick').focus();
      return;
    }
    if (!password) {
      showAuthError('Введите пароль.');
      $('#loginPass').focus();
      return;
    }
    showAuthError('');
    state.busy = 'login';
    setLoginBusy(true);
    try {
      const result = await api('/api/auth/login', { method: 'POST', body: { nickname, password } });
      if (result.status === 'pending') {
        $('#loginPass').value = '';
        startTwofa(result.challenge, result.ttl_seconds);
      } else if (result.status === 'approved') {
        $('#loginPass').value = '';
        await refreshState();
      }
    } catch (error) {
      let message = error.message || 'Не удалось войти';
      if (error.code === 'player_banned') {
        const detail = error.detail && typeof error.detail === 'object' ? error.detail : null;
        const reason = detail && detail.reason ? ` Причина: ${detail.reason}.` : '';
        message = `Аккаунт заблокирован.${reason}`;
      } else if (error.status === 401) {
        message = 'Неверный никнейм или пароль.';
      }
      showAuthError(message);
    } finally {
      state.busy = null;
      setLoginBusy(false);
    }
  }


  return { stopTwofa, startTwofa };
}
