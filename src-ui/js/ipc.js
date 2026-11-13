/**
 * Dual-Mode IPC Bridge for Nexus Net (Tauri v2 Desktop + Browser Mock Fallback)
 */

export const isTauri = typeof window !== 'undefined' &&
  Boolean(window.__TAURI__?.core?.invoke);

/**
 * Invokes a Tauri IPC command on the backend.
 * @param {string} command - IPC command name
 * @param {Object} [args={}] - Command payload
 * @returns {Promise<any>}
 */
export async function invoke(command, args = {}) {
  const safeArgs = args || {};
  if (typeof window !== 'undefined' && window.__TAURI__?.core?.invoke) {
    try {
      return await window.__TAURI__.core.invoke(command, safeArgs);
    } catch (error) {
      console.error(`[IPC Error: ${command}]`, error);
      throw error;
    }
  }
  throw new Error(`Tauri IPC runtime unavailable: cannot invoke '${command}'. window.__TAURI__.core.invoke is not defined.`);
}

/**
 * Listens for backend push events via Tauri IPC.
 * @param {string} event - Event name
 * @param {Function} callback - Event listener callback receiving { payload }
 * @returns {Promise<Function>} - Promise resolving to unlisten function
 */
export async function listen(event, callback) {
  if (typeof window !== 'undefined' && window.__TAURI__?.event?.listen) {
    try {
      return await window.__TAURI__.event.listen(event, callback);
    } catch (error) {
      console.error(`[IPC Listen Error: ${event}]`, error);
      throw error;
    }
  }
  throw new Error(`Tauri IPC runtime unavailable: cannot listen to '${event}'. window.__TAURI__.event.listen is not defined.`);
}

/**
 * Initializes custom titlebar window controls.
 */
export function initWindowControls() {
  const minBtn = document.getElementById('winMinimizeBtn');
  const maxBtn = document.getElementById('winMaximizeBtn');
  const closeBtn = document.getElementById('winCloseBtn');

  if (minBtn) {
    minBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().minimize();
      } else {
        console.debug('[Mock IPC] Window minimize clicked');
      }
    });
  }

  if (maxBtn) {
    maxBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().toggleMaximize();
      } else {
        console.debug('[Mock IPC] Window toggle maximize clicked');
      }
    });
  }

  if (closeBtn) {
    closeBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().close();
      } else {
        console.debug('[Mock IPC] Window close clicked (mock hide)');
      }
    });
  }
}
