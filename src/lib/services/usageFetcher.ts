import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { UsageData } from '../types';

interface RustUsageData {
  sessionPercent: number | null;
  sessionResetTime: string | null;
  weeklyAllModelsPercent: number | null;
  weeklyAllModelsReset: string | null;
  weeklySonnetPercent: number | null;
  weeklySonnetReset: string | null;
  extraSpent: number | null;
  extraLimit: number | null;
  extraBalance: number | null;
  extraPercent: number | null;
  extraReset: string | null;
  isLoggedIn: boolean;
  error: string | null;
}

interface FetchResult {
  success: boolean;
  data?: Partial<UsageData>;
  error?: string;
  isLoggedIn?: boolean;
}

export async function fetchUsageData(): Promise<FetchResult> {
  try {
    const result = await invoke<RustUsageData>('fetch_usage');

    if (!result.isLoggedIn) {
      return {
        success: false,
        isLoggedIn: false,
        error: result.error || 'Not logged in to Claude',
      };
    }

    if (result.error) {
      return {
        success: false,
        isLoggedIn: true,
        error: result.error,
      };
    }

    return {
      success: true,
      isLoggedIn: true,
      data: {
        sessionPercent: result.sessionPercent ?? 0,
        sessionResetTime: result.sessionResetTime ?? '',
        weeklyAllModelsPercent: result.weeklyAllModelsPercent ?? 0,
        weeklyAllModelsReset: result.weeklyAllModelsReset ?? '',
        weeklySonnetPercent: result.weeklySonnetPercent ?? 0,
        weeklySonnetReset: result.weeklySonnetReset ?? '',
        extraSpent: result.extraSpent,
        extraLimit: result.extraLimit,
        extraBalance: result.extraBalance,
        extraPercent: result.extraPercent,
        extraReset: result.extraReset,
      },
    };
  } catch (err) {
    return {
      success: false,
      error: `Failed to fetch usage: ${err}`,
    };
  }
}

export async function updateTrayLabel(label: string): Promise<void> {
  try {
    await invoke('update_tray_label', { label });
  } catch (err) {
    console.error('Failed to update tray label:', err);
  }
}

export async function updateTrayIcon(color: 'green' | 'orange' | 'red'): Promise<void> {
  try {
    await invoke('update_tray_icon', { color });
  } catch (err) {
    console.error('Failed to update tray icon:', err);
  }
}

export async function listenForRefreshRequests(callback: () => void): Promise<() => void> {
  const unlisten = await listen('refresh-requested', callback);
  return unlisten;
}

export async function openLoginWindow(): Promise<void> {
  try {
    await invoke('open_login_window');
  } catch (err) {
    console.error('Failed to open login window:', err);
  }
}

export async function listenForLoginSuccess(callback: () => void): Promise<() => void> {
  const unlisten = await listen('login-success', callback);
  return unlisten;
}
