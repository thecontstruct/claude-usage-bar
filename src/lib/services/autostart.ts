import { enable, disable, isEnabled } from '@tauri-apps/plugin-autostart';

export async function enableAutostart(): Promise<void> {
  try {
    await enable();
    console.log('Autostart enabled');
  } catch (err) {
    console.error('Failed to enable autostart:', err);
  }
}

export async function disableAutostart(): Promise<void> {
  try {
    await disable();
    console.log('Autostart disabled');
  } catch (err) {
    console.error('Failed to disable autostart:', err);
  }
}

export async function isAutostartEnabled(): Promise<boolean> {
  try {
    return await isEnabled();
  } catch (err) {
    console.error('Failed to check autostart status:', err);
    return false;
  }
}

// Enable autostart by default on first run
export async function initAutostart(): Promise<void> {
  const enabled = await isAutostartEnabled();
  if (!enabled) {
    await enableAutostart();
  }
}
