import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { UsageSnapshot } from '../types';

export async function getUsageSnapshot(): Promise<UsageSnapshot | null> {
  try {
    return await invoke<UsageSnapshot | null>('get_usage_snapshot');
  } catch (err) {
    console.error('Failed to read usage snapshot:', err);
    return null;
  }
}

export async function refreshUsageNow(): Promise<UsageSnapshot> {
  return await invoke<UsageSnapshot>('refresh_usage_now');
}

export async function listenForUsageUpdates(
  callback: (snapshot: UsageSnapshot) => void,
): Promise<() => void> {
  return await listen<UsageSnapshot>('usage-updated', (event) => callback(event.payload));
}
