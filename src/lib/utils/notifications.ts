import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from '@tauri-apps/plugin-notification';

// Track which thresholds have been notified for the current session
let notified80 = false;
let notified95 = false;

export function resetNotificationFlags(): void {
  notified80 = false;
  notified95 = false;
}

export async function checkAndNotify(
  percent: number,
  resetTime: string
): Promise<void> {
  // Check permissions
  let permissionGranted = await isPermissionGranted();
  if (!permissionGranted) {
    const permission = await requestPermission();
    permissionGranted = permission === 'granted';
  }

  if (!permissionGranted) {
    console.warn('Notification permission not granted');
    return;
  }

  // Check 95% threshold first (higher priority)
  if (percent >= 95 && !notified95) {
    notified95 = true;
    notified80 = true; // Also mark 80% as notified
    await sendNotification({
      title: 'Claude Usage Critical',
      body: `Session at ${percent}%! Resets in ${resetTime}`,
    });
    return;
  }

  // Check 80% threshold
  if (percent >= 80 && !notified80) {
    notified80 = true;
    await sendNotification({
      title: 'Claude Usage Warning',
      body: `Session at ${percent}%. Resets in ${resetTime}`,
    });
  }
}

// Reset flags when session resets (call this when reset time changes significantly)
export function onSessionReset(): void {
  resetNotificationFlags();
}
