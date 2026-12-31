/**
 * Tauri v2 IPC Command and Event Bridge for Nexus Net
 */

export const isTauri = typeof window !== 'undefined' &&
  Boolean(window.__TAURI__?.core?.invoke);

/**
 * Invokes a Tauri backend IPC command.
 * @param {string} command - IPC command name
 * @param {Object} [args={}] - Command payload
 * @returns {Promise<any>}
 */
export async function invoke(command, args = {}) {
  const safeArgs = args || {};
  const tauriInvoke = typeof window !== 'undefined' ? window.__TAURI__?.core?.invoke : undefined;
  if (typeof tauriInvoke !== 'function') {
    throw new Error('Tauri IPC runtime unavailable');
  }
  return await tauriInvoke(command, safeArgs);
}

/**
 * Subscribes to Tauri backend push events.
 * @param {string} event - Event name
 * @param {Function} callback - Event listener callback receiving { payload }
 * @returns {Promise<Function>} - Promise resolving to unlisten function
 */
export async function listen(event, callback) {
  const tauriListen = typeof window !== 'undefined' ? window.__TAURI__?.event?.listen : undefined;
  if (typeof tauriListen !== 'function') {
    throw new Error('Tauri event runtime unavailable');
  }
  return await tauriListen(event, callback);
}

/**
 * Initializes custom titlebar window controls.
 */
export function initWindowControls() {
  const minBtn = document.getElementById('winMinimizeBtn');
  const maxBtn = document.getElementById('winMaximizeBtn');
  const closeBtn = document.getElementById('winCloseBtn');

  const getWin = () => (typeof window !== 'undefined' ? window.__TAURI__?.window?.getCurrentWindow?.() : null);

  if (minBtn) {
    minBtn.addEventListener('click', async () => {
      const win = getWin();
      if (win) await win.minimize();
    });
  }

  if (maxBtn) {
    maxBtn.addEventListener('click', async () => {
      const win = getWin();
      if (win) await win.toggleMaximize();
    });
  }

  if (closeBtn) {
    closeBtn.addEventListener('click', async () => {
      const win = getWin();
      if (win) await win.close();
    });
  }
}
