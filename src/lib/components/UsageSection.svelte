<script lang="ts">
  import UsageBar from './UsageBar.svelte';
  import type { UsageColor } from '$lib/types';

  interface Props {
    title: string;
    percent: number;
    resetTime: string;
    color: UsageColor;
    timeElapsedPercent?: number;
  }

  let { title, percent, resetTime, color, timeElapsedPercent }: Props = $props();
</script>

<div class="usage-section">
  <div class="section-header">
    <span class="section-title">{title}</span>
    <span class="reset-time">Resets: {resetTime}</span>
  </div>
  <UsageBar {percent} {color} />
  {#if timeElapsedPercent !== undefined}
    <div class="time-bar-container">
      <div class="time-bar">
        <div
          class="time-bar-fill"
          style="width: {Math.min(timeElapsedPercent, 100)}%;"
        ></div>
      </div>
      <span class="time-label">{timeElapsedPercent}%</span>
    </div>
  {/if}
</div>

<style>
  .usage-section {
    padding: 12px 0;
    border-bottom: 1px solid #3f3f46;
  }

  .usage-section:last-child {
    border-bottom: none;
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

  .time-bar-container {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
  }

  .time-bar {
    flex: 1;
    height: 6px;
    background-color: #3f3f46;
    border-radius: 3px;
    overflow: hidden;
  }

  .time-bar-fill {
    height: 100%;
    background-color: #6b7280;
    border-radius: 3px;
    transition: width 0.3s ease;
  }

  .time-label {
    font-size: 10px;
    color: #6b7280;
    min-width: 40px;
    text-align: right;
  }

  @media (prefers-color-scheme: light) {
    .usage-section {
      border-bottom-color: #e4e4e7;
    }

    .section-title {
      color: #18181b;
    }

    .reset-time {
      color: #71717a;
    }

    .time-bar {
      background-color: #e4e4e7;
    }

    .time-bar-fill {
      background-color: #9ca3af;
    }

    .time-label {
      color: #9ca3af;
    }
  }
</style>
