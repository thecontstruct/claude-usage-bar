import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { UsageData } from '../types';

export interface RustUsageData {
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

export interface FetchResult {
  success: boolean;
  data?: Partial<UsageData>;
  error?: string;
  isLoggedIn?: boolean;
}

export function mapRustUsage(result: RustUsageData): FetchResult {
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
}

export async function fetchUsageData(): Promise<FetchResult> {
  try {
    const result = await invoke<RustUsageData>('fetch_usage');
    return mapRustUsage(result);
  } catch (err) {
    return {
      success: false,
      error: `Failed to fetch usage: ${err}`,
    };
  }
}

export async function refreshUsageNow(): Promise<FetchResult> {
  try {
    const result = await invoke<RustUsageData>('refresh_usage_now');
    return mapRustUsage(result);
  } catch (err) {
    return {
      success: false,
      error: `Failed to fetch usage: ${err}`,
    };
  }
}

export async function listenForUsageUpdates(
  callback: (result: FetchResult) => void,
): Promise<() => void> {
  const unlisten = await listen<RustUsageData>('usage-updated', (event) => {
    callback(mapRustUsage(event.payload));
  });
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
