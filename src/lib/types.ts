export interface Meter {
  percent: number | null;
  resetText: string | null;
  elapsedPercent: number | null;
}

export interface ScopedMeter {
  name: string;
  percent: number;
  resetText: string | null;
}

export interface Credits {
  spentText: string; // "CA$150.72"
  limitText: string; // "CA$250.00"
  percent: number; // 60
  resetText: string | null; // "Jan 1"
}

export interface AccountUsage {
  id: string; // "a"
  label: string; // "A"
  name: string; // "Account A"
  subscription: string | null; // "Max"
  source: 'oauth' | 'cli' | 'error';
  session: Meter | null;
  weekly: Meter | null;
  scoped: ScopedMeter[];
  credits: Credits | null;
  creditsNote: string | null; // "Credits unavailable"
  error: string | null;
}

export interface UsageSnapshot {
  accounts: AccountUsage[];
  updatedAt: string; // ISO time
}

export type UsageColor = 'green' | 'orange' | 'red';

export function getColorForPercent(percent: number): UsageColor {
  if (percent >= 95) return 'red';
  if (percent >= 80) return 'orange';
  return 'green';
}
