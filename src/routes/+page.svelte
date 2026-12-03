<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { exit } from '@tauri-apps/plugin-process';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import UsageSection from '$lib/components/UsageSection.svelte';
  import { type UsageSnapshot, getColorForPercent } from '$lib/types';
  import {
    getUsageSnapshot,
    refreshUsageNow,
    listenForUsageUpdates,
  } from '$lib/services/usageFetcher';
  import { initAutostart } from '$lib/services/autostart';

  let snapshot: UsageSnapshot | null = $state(null);
  let loadError: string | null = $state(null);
  // A refresh is in progress (for the spinning button)
  let isRefreshing = $state(false);

  let unlistenUsage: (() => void) | null = null;
  let unlistenFocus: (() => void) | null = null;

  function formatLastUpdated(iso: string | undefined): string {
    if (!iso) return '--';
    return new Date(iso).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  async function refresh() {
    isRefreshing = true;
    loadError = null;
    try {
      snapshot = await refreshUsageNow();
    } catch (err) {
      loadError = `Error: ${err}`;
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

    unlistenUsage = await listenForUsageUpdates((next) => {
      snapshot = next;
      isRefreshing = false;
    });

    // The first check may have finished before this window was ready.
    const current = await getUsageSnapshot();
    if (current && !snapshot) {
      snapshot = current;
    }

    // Hide window when it loses focus
    const appWindow = getCurrentWindow();
    unlistenFocus = await appWindow.onFocusChanged(({ payload: focused }) => {
      if (!focused) {
        appWindow.hide();
      }
    });
  });

  onDestroy(() => {
    if (unlistenUsage) {
      unlistenUsage();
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
    {#if loadError}
      <div class="error">
        <span class="error-icon">!</span>
        <span>{loadError}</span>
      </div>
    {/if}
    {#if !snapshot}
      <div class="loading">
        <span class="loading-spinner"></span>
        <span>Loading usage data...</span>
      </div>
    {:else}
      {#each snapshot.accounts as account (account.id)}
        <section class="account">
          <div class="account-header">
            <span class="account-name">{account.name}</span>
            {#if account.subscription}
              <span class="account-badge">{account.subscription}</span>
            {/if}
          </div>

          {#if account.error}
            <div class="error">
              <span class="error-icon">!</span>
              <span>{account.error}</span>
            </div>
          {:else}
            {#if account.session && account.session.percent !== null}
              <UsageSection
                title="Current Session"
                percent={account.session.percent}
                resetTime={account.session.resetText ?? '–'}
                color={getColorForPercent(account.session.percent)}
                timeElapsedPercent={account.session.elapsedPercent ?? undefined}
              />
            {/if}

            {#if account.weekly && account.weekly.percent !== null}
              <UsageSection
                title="Weekly - All Models"
                percent={account.weekly.percent}
                resetTime={account.weekly.resetText ?? '–'}
                color={getColorForPercent(account.weekly.percent)}
              />
            {/if}

            {#each account.scoped as scoped (scoped.name)}
              <UsageSection
                title={`Weekly - ${scoped.name}`}
                percent={scoped.percent}
                resetTime={scoped.resetText ?? '–'}
                color={getColorForPercent(scoped.percent)}
              />
            {/each}

            {#if account.credits}
              <div class="extra-section">
                <div class="section-header">
                  <span class="section-title">Usage credits</span>
                  <span class="reset-time">Resets: {account.credits.resetText ?? '–'}</span>
                </div>
                <div class="extra-details">
                  <div class="extra-row">
                    <span class="extra-label">Spent</span>
                    <span class="extra-value">{account.credits.spentText} / {account.credits.limitText}</span>
                  </div>
                </div>
                <div class="extra-bar-container">
                  <div class="extra-bar">
                    <div
                      class="extra-bar-fill"
                      style="width: {Math.min(account.credits.percent, 100)}%;"
                    ></div>
                  </div>
                  <span class="extra-percent">{account.credits.percent}%</span>
                </div>
              </div>
            {:else if account.creditsNote}
              <div class="note">{account.creditsNote}</div>
            {/if}
          {/if}
        </section>
      {/each}
    {/if}
  </main>

  <footer class="footer">
    <span class="last-updated">
      {#if isRefreshing}
        Refreshing...
      {:else}
        Updated: {formatLastUpdated(snapshot?.updatedAt)}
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
    height: 620px;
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

  .account {
    padding: 4px 0 8px;
    border-bottom: 2px solid #3f3f46;
  }

  .account:last-child {
    border-bottom: none;
  }

  .account-header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 0 2px;
  }

  .account-name {
    font-size: 14px;
    font-weight: 600;
    color: #fafafa;
  }

  .account-badge {
    font-size: 10px;
    padding: 1px 6px;
    border-radius: 8px;
    background-color: #3f3f46;
    color: #d4d4d8;
  }

  .note {
    margin-top: 8px;
    font-size: 11px;
    color: #71717a;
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
    .account {
      border-bottom-color: #e4e4e7;
    }

    .account-name {
      color: #18181b;
    }

    .account-badge {
      background-color: #e4e4e7;
      color: #3f3f46;
    }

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
