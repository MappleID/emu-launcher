'use strict';
// Gamepad control for both windows, using the built-in Gamepad API.
(() => {
  const launcher = window.LAUNCHER; // set by app.js; absent in the themes window
  const $ = id => document.getElementById(id);

  // Button numbers of the "standard" mapping: 0 is the bottom face button, 2 the left one.
  const BUTTONS = {
    0: 'confirm', 1: 'back', 2: 'menu', 4: 'previous', 5: 'next', 9: 'start',
    12: 'ArrowUp', 13: 'ArrowDown', 14: 'ArrowLeft', 15: 'ArrowRight',
  };
  const REPEAT_DELAY = 400;
  const REPEAT_EVERY = 120;

  // Per pad: whether it may act, where its stick points and when each held action fires next.
  const pads = new Map();

  // Nothing acts again until every button has been let go.
  function disarm() {
    pads.forEach(pad => { pad.armed = false; pad.held.clear(); });
  }

  // The left stick as one direction; a pushed stick stays pushed until it is well back.
  function stickDirection(axes, previous) {
    const [x = 0, y = 0] = axes;
    if (Math.max(Math.abs(x), Math.abs(y)) < (previous ? 0.35 : 0.5)) return null;
    if (Math.abs(x) > Math.abs(y)) return x < 0 ? 'ArrowLeft' : 'ArrowRight';
    return y < 0 ? 'ArrowUp' : 'ArrowDown';
  }

  function poll() {
    const connected = [...(navigator.getGamepads?.() || [])].filter(p => p && p.connected !== false);
    const indexes = new Set(connected.map(p => p.index));
    pads.forEach((_, index) => { if (!indexes.has(index)) pads.delete(index); });
    const ignore = !document.hasFocus() || !!launcher?.busy();
    const now = performance.now();

    for (const gamepad of connected) {
      let pad = pads.get(gamepad.index);
      if (!pad) pads.set(gamepad.index, pad = { armed: false, stick: null, held: new Map() });
      pad.stick = stickDirection(gamepad.axes, pad.stick);
      const pressed = gamepad.buttons.flatMap((button, i) => button.pressed ? [i] : []);
      const idle = !pressed.length && !pad.stick;

      if (ignore || !pad.armed) {
        pad.held.clear();
        pad.armed = !ignore && idle;
        continue;
      }

      const active = new Set(pressed.map(i => BUTTONS[i]).filter(Boolean));
      if (pad.stick) active.add(pad.stick);
      pad.held.forEach((_, action) => { if (!active.has(action)) pad.held.delete(action); });

      for (const action of active) {
        const direction = action.startsWith('Arrow');
        const due = pad.held.get(action);
        if (due !== undefined && (!direction || now < due)) continue;
        pad.held.set(action, now + (due === undefined ? REPEAT_DELAY : REPEAT_EVERY));
        // A button may open or close something: whatever is still held must not reach it.
        if (!direction) disarm();
        act(action);
        if (!direction) return;
      }
    }
  }

  // ---------- Focus inside a dialog or the themes window ----------

  // The colour picker is a system dialog that a pad cannot drive, so it is left out.
  const CONTROLS = 'button:enabled, input:enabled:not([type="color"])';
  // A radio button is invisible; its label is what is on screen.
  const shown = control => control.type === 'radio' ? control.closest('label') : control;
  const box = control => shown(control).getBoundingClientRect();

  function focusControl(control) {
    if (!control) return;
    control.focus({ preventScroll: true });
    shown(control).scrollIntoView({ block: 'nearest' });
  }

  // Controls side by side share a row.
  function rowsOf(controls) {
    const group = c => c.closest('.dir, .actions, .picker, .segmented') || c;
    const rows = [];
    controls.forEach(control => {
      const row = rows[rows.length - 1];
      const previous = row?.[row.length - 1];
      if (previous && group(previous) === group(control) && box(control).top < box(previous).bottom) row.push(control);
      else rows.push([control]);
    });
    return rows;
  }

  function steer(root, direction) {
    const controls = [...root.querySelectorAll(CONTROLS)].filter(c => c.getClientRects().length);
    const current = document.activeElement;
    if (!controls.includes(current)) return focusControl(controls[0]);
    const sideways = direction === 'ArrowLeft' || direction === 'ArrowRight';
    const step = direction === 'ArrowLeft' || direction === 'ArrowUp' ? -1 : 1;

    if (sideways && current.type === 'range') {
      if (step < 0) current.stepDown();
      else current.stepUp();
      current.dispatchEvent(new Event('input', { bubbles: true }));
      return;
    }
    const rows = rowsOf(controls);
    const at = rows.findIndex(row => row.includes(current));
    if (sideways) return focusControl(rows[at][rows[at].indexOf(current) + step]);
    const next = rows[at + step];
    if (!next) return;
    const middle = control => box(control).left + box(control).width / 2;
    const x = middle(current);
    focusControl(next.reduce((a, b) => Math.abs(middle(b) - x) < Math.abs(middle(a) - x) ? b : a));
  }

  // Presses whatever has focus. Text boxes need a keyboard, so they are left alone.
  function press(root) {
    const current = document.activeElement;
    if (root.contains(current) && current.matches('button, input[type="radio"]')) current.click();
  }

  // ---------- What each action does ----------

  function inThemes(action) {
    const form = $('look-form');
    if (action.startsWith('Arrow')) steer(form, action);
    else if (action === 'confirm') press(form);
    else if (action === 'back') $('look-cancel').click();
  }

  function inMenu(action) {
    const items = launcher.menuItems();
    if (action === 'ArrowUp' || action === 'ArrowDown') {
      const step = action === 'ArrowDown' ? 1 : -1;
      items[(items.indexOf(document.activeElement) + step + items.length) % items.length].focus();
    } else if (action === 'confirm') press($('menu'));
    else if (action === 'back' || action === 'menu') launcher.closeMenu();
  }

  function inDialog(dialog, action) {
    if (action.startsWith('Arrow')) steer(dialog, action);
    else if (action === 'back') dialog.close();
    else if (action === 'confirm') {
      // Confirming from the title box saves, like Enter.
      if (document.activeElement === $('rename-input')) $('rename-form').requestSubmit();
      else press(dialog);
    }
  }

  function inLibrary(action) {
    const game = launcher.selectedGame();
    if (action.startsWith('Arrow')) launcher.move(action);
    else if (action === 'confirm') {
      if (game) launcher.launch(game.id);
      else if (!$('empty').hidden) $('empty-action').click();
    } else if (action === 'back') {
      const toast = $('toasts').lastElementChild;
      if (toast) toast.remove();
      else if ($('search').value) launcher.clearSearch();
    } else if (action === 'menu') {
      const card = launcher.selectedCard();
      if (!card) return;
      card.scrollIntoView({ block: 'nearest' });
      launcher.openMenu(card);
    } else if (action === 'previous' || action === 'next') {
      const { tabs } = launcher;
      const step = action === 'next' ? 1 : -1;
      launcher.setTab(tabs[(tabs.indexOf(launcher.tab()) + step + tabs.length) % tabs.length]);
    } else if (action === 'start') launcher.openSettings();
  }

  function act(action) {
    // Shows a focus ring that the browser would not draw after mouse use.
    document.documentElement.classList.add('pad');
    if (!launcher) return inThemes(action);
    if (!$('menu-layer').hidden) return inMenu(action);
    const dialog = document.querySelector('dialog[open]');
    if (dialog) return inDialog(dialog, action);
    inLibrary(action);
  }

  const mouseOrKeys = () => document.documentElement.classList.remove('pad');
  window.addEventListener('mousedown', mouseOrKeys);
  window.addEventListener('keydown', mouseOrKeys);
  window.addEventListener('blur', disarm);
  window.addEventListener('focus', disarm);
  setInterval(poll, 16);
})();
