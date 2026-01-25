export interface UsageData {
  sessionPercent: number;
  sessionResetTime: string;      // "1 hr 57 min"
  weeklyAllModelsPercent: number;
  weeklyAllModelsReset: string;  // "Thu 11:00 AM"
  weeklySonnetPercent: number;
  weeklySonnetReset: string;     // "Mon 5:00 PM"
  extraSpent: number | null;     // 3.01
  extraLimit: number | null;     // 20
  extraBalance: number | null;   // 27.11
  extraPercent: number | null;   // 15
  extraReset: string | null;     // "Feb 1"
  lastUpdated: Date;
  error: string | null;
  isLoading: boolean;
  isLoggedIn: boolean;
}

export type UsageColor = 'green' | 'orange' | 'red';

export function getColorForPercent(percent: number): UsageColor {
  if (percent >= 95) return 'red';
  if (percent >= 80) return 'orange';
  return 'green';
}

const SESSION_DURATION_MINUTES = 5 * 60; // 5 hours

/**
 * Parse reset time string like "2 hr 37 min" and calculate elapsed percentage
 */
export function getTimeElapsedPercent(resetTime: string): number {
  const hrMatch = resetTime.match(/(\d+)\s*hr/);
  const minMatch = resetTime.match(/(\d+)\s*min/);

  const hours = hrMatch ? parseInt(hrMatch[1], 10) : 0;
  const minutes = minMatch ? parseInt(minMatch[1], 10) : 0;

  const remainingMinutes = hours * 60 + minutes;
  const elapsedMinutes = SESSION_DURATION_MINUTES - remainingMinutes;

  return Math.max(0, Math.min(100, Math.round((elapsedMinutes / SESSION_DURATION_MINUTES) * 100)));
}
