<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { exit } from '@tauri-apps/plugin-process';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import UsageSection from '$lib/components/UsageSection.svelte';
  import { type UsageData, getColorForPercent, getTimeElapsedPercent } from '$lib/types';
  import {
    fetchUsageData,
    updateTrayLabel,
    updateTrayIcon,
    listenForRefreshRequests,
    openLoginWindow,
    listenForLoginSuccess,
  } from '$lib/services/usageFetcher';
  import { checkAndNotify, resetNotificationFlags } from '$lib/utils/notifications';
  import { initAutostart } from '$lib/services/autostart';

  const REFRESH_INTERVAL = 5 * 60 * 1000; // 5 minutes

  let usageData: UsageData = $state({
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
    isLoading: true,
    isLoggedIn: true,
  });

  // Track if we have successfully loaded data at least once
  let hasLoadedOnce = $state(false);
  // Track if a refresh is in progress (for showing subtle indicator)
  let isRefreshing = $state(false);

  let refreshInterval: ReturnType<typeof setInterval> | null = null;
  let unlistenRefresh: (() => void) | null = null;
  let unlistenLogin: (() => void) | null = null;
  let unlistenFocus: (() => void) | null = null;
  let previousResetTime = '';

  async function handleLogin() {
    await openLoginWindow();
  }

  function formatLastUpdated(date: Date): string {
    return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  async function refresh() {
    // Only show full loading screen on initial load (no data yet)
    // Otherwise show subtle refresh indicator
    if (!hasLoadedOnce) {
      usageData.isLoading = true;
    }
    isRefreshing = true;
    usageData.error = null;

    try {
      const result = await fetchUsageData();

      if (result.success && result.data) {
        // Check if session reset happened (reset time changed significantly)
        if (previousResetTime && result.data.sessionResetTime !== previousResetTime) {
          resetNotificationFlags();
        }
        previousResetTime = result.data.sessionResetTime || '';

        // Update usage data
        usageData = {
          ...usageData,
          ...result.data,
          lastUpdated: new Date(),
          isLoading: false,
          isLoggedIn: true,
          error: null,
        };
        hasLoadedOnce = true;

        // Update tray
        const color = getColorForPercent(usageData.sessionPercent);
        await updateTrayLabel(`${usageData.sessionPercent}%`);
        await updateTrayIcon(color);

        // Check notifications
        await checkAndNotify(usageData.sessionPercent, usageData.sessionResetTime);
      } else {
        usageData.isLoading = false;
        if (result.isLoggedIn === false) {
          usageData.isLoggedIn = false;
          usageData.error = 'Not logged in to Claude. Please log in via Safari.';
          await updateTrayLabel('?');
        } else {
          usageData.error = result.error || 'Failed to fetch usage data';
        }
      }
    } catch (err) {
      usageData.isLoading = false;
      usageData.error = `Error: ${err}`;
    } finally {
      isRefreshing = false;
    }
  }

  async function quit() {
    await exit(0);
  }

  onMount(async () => {
    // Initialize autostart on first run
    await initAutostart();

    // Initial fetch
    await refresh();

    // Set up auto-refresh
    refreshInterval = setInterval(refresh, REFRESH_INTERVAL);

    // Listen for refresh requests from tray menu
    unlistenRefresh = await listenForRefreshRequests(refresh);

    // Listen for login success to auto-refresh
    unlistenLogin = await listenForLoginSuccess(async () => {
      await refresh();
    });

    // Hide window when it loses focus
    const appWindow = getCurrentWindow();
    unlistenFocus = await appWindow.onFocusChanged(({ payload: focused }) => {
      if (!focused) {
        appWindow.hide();
      }
    });
  });

  onDestroy(() => {
    if (refreshInterval) {
      clearInterval(refreshInterval);
    }
    if (unlistenRefresh) {
      unlistenRefresh();
    }
    if (unlistenLogin) {
      unlistenLogin();
    }
    if (unlistenFocus) {
      unlistenFocus();
    }
  });
</script>

<div class="popup">
  <header class="header">
    <h1>Claude Usage</h1>
  </header>

  <main class="content">
    {#if usageData.isLoading}
      <div class="loading">
        <span class="loading-spinner"></span>
        <span>Loading usage data...</span>
      </div>
    {:else if !usageData.isLoggedIn}
      <div class="not-logged-in">
        <span class="info-icon">i</span>
        <div class="login-content">
          <span>Please log in to Claude to view usage data.</span>
          <button class="login-button" onclick={handleLogin}>Sign in to Claude</button>
        </div>
      </div>
    {:else if usageData.error}
      <div class="error">
        <span class="error-icon">!</span>
        <span>{usageData.error}</span>
      </div>
    {:else}
      <UsageSection
        title="Current Session"
        percent={usageData.sessionPercent}
        resetTime={usageData.sessionResetTime}
        color={getColorForPercent(usageData.sessionPercent)}
        timeElapsedPercent={getTimeElapsedPercent(usageData.sessionResetTime)}
      />

      <UsageSection
        title="Weekly - All Models"
        percent={usageData.weeklyAllModelsPercent}
        resetTime={usageData.weeklyAllModelsReset}
        color={getColorForPercent(usageData.weeklyAllModelsPercent)}
      />

      <UsageSection
        title="Weekly - Sonnet Only"
        percent={usageData.weeklySonnetPercent}
        resetTime={usageData.weeklySonnetReset}
        color={getColorForPercent(usageData.weeklySonnetPercent)}
      />

      {#if usageData.extraSpent !== null}
        <div class="extra-section">
          <div class="section-header">
            <span class="section-title">Extra Usage</span>
            <span class="reset-time">Resets: {usageData.extraReset}</span>
          </div>
          <div class="extra-details">
            <div class="extra-row">
              <span class="extra-label">Spent</span>
              <span class="extra-value">{usageData.extraSpent?.toFixed(2)} / {usageData.extraLimit?.toFixed(2)}</span>
            </div>
            <div class="extra-row">
              <span class="extra-label">Balance</span>
              <span class="extra-value balance">{usageData.extraBalance?.toFixed(2)}</span>
            </div>
          </div>
          <div class="extra-bar-container">
            <div class="extra-bar">
              <div
                class="extra-bar-fill"
                style="width: {Math.min(usageData.extraPercent ?? 0, 100)}%;"
              ></div>
            </div>
            <span class="extra-percent">{usageData.extraPercent}%</span>
          </div>
        </div>
      {/if}
    {/if}
  </main>

  <footer class="footer">
    <span class="last-updated">
      {#if isRefreshing}
        Refreshing...
      {:else}
        Updated: {formatLastUpdated(usageData.lastUpdated)}
      {/if}
    </span>
    <div class="footer-actions">
      <button class="icon-button" class:spinning={isRefreshing} onclick={refresh} title="Refresh" disabled={isRefreshing}>
        <span class="refresh-icon">&#x21bb;</span>
      </button>
      <button class="quit-button" onclick={quit}>Quit</button>
    </div>
  </footer>
</div>

<style>
  :global(*) {
    margin: 0;
    padding: 0;
    box-sizing: border-box;
  }

  :global(body) {
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;
    font-size: 14px;
    line-height: 1.4;
    color: #fafafa;
    background-color: #18181b;
    -webkit-font-smoothing: antialiased;
    -moz-osx-font-smoothing: grayscale;
  }

  .popup {
    width: 320px;
    height: 400px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .header {
    padding: 16px;
    border-bottom: 1px solid #3f3f46;
  }

  .header h1 {
    font-size: 16px;
    font-weight: 600;
    color: #fafafa;
  }

  .content {
    flex: 1;
    padding: 4px 16px;
    overflow-y: auto;
  }

  .error {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px;
    background-color: #7f1d1d;
    border-radius: 6px;
    margin-top: 12px;
  }

  .error-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    background-color: #ef4444;
    border-radius: 50%;
    font-size: 12px;
    font-weight: bold;
  }

  .loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 40px 12px;
    color: #a1a1aa;
    font-size: 13px;
  }

  .loading-spinner {
    width: 20px;
    height: 20px;
    border: 2px solid #3f3f46;
    border-top-color: #a1a1aa;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .not-logged-in {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px;
    background-color: #1e3a5f;
    border-radius: 6px;
    margin-top: 12px;
    font-size: 13px;
  }

  .info-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    background-color: #3b82f6;
    border-radius: 50%;
    font-size: 12px;
    font-weight: bold;
    color: #ffffff;
    flex-shrink: 0;
  }

  .login-content {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .login-button {
    padding: 8px 16px;
    background-color: #3b82f6;
    border: none;
    border-radius: 6px;
    color: #ffffff;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s ease;
  }

  .login-button:hover {
    background-color: #2563eb;
  }

  .extra-section {
    padding: 12px 0;
    border-bottom: 1px solid #3f3f46;
  }

  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }

  .section-title {
    font-size: 13px;
    font-weight: 500;
    color: #fafafa;
  }

  .reset-time {
    font-size: 11px;
    color: #a1a1aa;
  }

  .extra-details {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 8px;
  }

  .extra-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .extra-label {
    font-size: 12px;
    color: #a1a1aa;
  }

  .extra-value {
    font-size: 12px;
    color: #fafafa;
    font-weight: 500;
  }

  .extra-value.balance {
    color: #22c55e;
  }

  .extra-bar-container {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .extra-bar {
    flex: 1;
    height: 8px;
    background-color: #3f3f46;
    border-radius: 4px;
    overflow: hidden;
  }

  .extra-bar-fill {
    height: 100%;
    background-color: #a855f7;
    border-radius: 4px;
    transition: width 0.3s ease;
  }

  .extra-percent {
    font-size: 12px;
    font-weight: 600;
    min-width: 40px;
    text-align: right;
    color: #a855f7;
  }

  .footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 16px;
    border-top: 1px solid #3f3f46;
    background-color: #27272a;
  }

  .last-updated {
    font-size: 11px;
    color: #71717a;
  }

  .footer-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .icon-button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    background-color: transparent;
    border: 1px solid #3f3f46;
    border-radius: 6px;
    color: #a1a1aa;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .icon-button:hover:not(:disabled) {
    background-color: #3f3f46;
    color: #fafafa;
  }

  .icon-button:disabled {
    cursor: not-allowed;
    opacity: 0.7;
  }

  .icon-button.spinning .refresh-icon {
    animation: spin 0.8s linear infinite;
  }

  .refresh-icon {
    font-size: 16px;
    display: inline-block;
  }

  .quit-button {
    padding: 6px 12px;
    background-color: transparent;
    border: 1px solid #3f3f46;
    border-radius: 6px;
    color: #a1a1aa;
    font-size: 12px;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .quit-button:hover {
    background-color: #7f1d1d;
    border-color: #991b1b;
    color: #fafafa;
  }

  /* Light mode */
  @media (prefers-color-scheme: light) {
    :global(body) {
      color: #18181b;
      background-color: #ffffff;
    }

    .header {
      border-bottom-color: #e4e4e7;
    }

    .header h1 {
      color: #18181b;
    }

    .error {
      background-color: #fee2e2;
    }

    .error-icon {
      color: #ffffff;
    }

    .loading {
      color: #71717a;
    }

    .loading-spinner {
      border-color: #e4e4e7;
      border-top-color: #71717a;
    }

    .not-logged-in {
      background-color: #dbeafe;
      color: #1e40af;
    }

    .extra-section {
      border-bottom-color: #e4e4e7;
    }

    .section-title {
      color: #18181b;
    }

    .reset-time {
      color: #71717a;
    }

    .extra-label {
      color: #71717a;
    }

    .extra-value {
      color: #18181b;
    }

    .extra-bar {
      background-color: #e4e4e7;
    }

    .footer {
      border-top-color: #e4e4e7;
      background-color: #fafafa;
    }

    .icon-button {
      border-color: #e4e4e7;
      color: #71717a;
    }

    .icon-button:hover:not(:disabled) {
      background-color: #e4e4e7;
      color: #18181b;
    }

    .quit-button {
      border-color: #e4e4e7;
      color: #71717a;
    }

    .quit-button:hover {
      background-color: #fee2e2;
      border-color: #fecaca;
      color: #991b1b;
    }
  }
</style>
