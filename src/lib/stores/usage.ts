import { writable, derived } from 'svelte/store';
import type { UsageData } from '../types';

// Initial state with null/default values
const initialState: UsageData = {
  sessionPercent: 0,
  sessionResetTime: '',
  weeklyAllModelsPercent: 0,
  weeklyAllModelsReset: '',
  weeklySonnetPercent: 0,
  weeklySonnetReset: '',
  extraSpent: null,
  extraLimit: null,
  extraBalance: null,
  extraPercent: null,
  extraReset: null,
  lastUpdated: new Date(),
  error: null,
  isLoading: false,
  isLoggedIn: true,
};

// Main store
export const usageStore = writable<UsageData>(initialState);

// Derived store for the color based on session percentage
export const sessionColor = derived(usageStore, ($usage) => {
  if ($usage.sessionPercent >= 95) return 'red';
  if ($usage.sessionPercent >= 80) return 'orange';
  return 'green';
});

// Derived store for tray label
export const trayLabel = derived(usageStore, ($usage) => {
  if ($usage.error) return '?';
  if (!$usage.isLoggedIn) return '?';
  return `${$usage.sessionPercent}%`;
});

// Track notification state to avoid duplicates
let notified80 = false;
let notified95 = false;

export function resetNotificationFlags() {
  notified80 = false;
  notified95 = false;
}

export function shouldNotify80(percent: number): boolean {
  if (percent >= 80 && !notified80) {
    notified80 = true;
    return true;
  }
  return false;
}

export function shouldNotify95(percent: number): boolean {
  if (percent >= 95 && !notified95) {
    notified95 = true;
    return true;
  }
  return false;
}

// Helper to update store with new data
export function updateUsageData(data: Partial<UsageData>) {
  usageStore.update((current) => ({
    ...current,
    ...data,
    lastUpdated: new Date(),
    error: null,
  }));
}

// Helper to set error state
export function setError(error: string) {
  usageStore.update((current) => ({
    ...current,
    error,
    isLoading: false,
  }));
}

// Helper to set loading state
export function setLoading(isLoading: boolean) {
  usageStore.update((current) => ({
    ...current,
    isLoading,
  }));
}

// Helper to set logged out state
export function setLoggedOut() {
  usageStore.update((current) => ({
    ...current,
    isLoggedIn: false,
    error: 'Not logged in to Claude. Please log in via Safari.',
  }));
}
