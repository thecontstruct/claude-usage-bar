<script lang="ts">
  import type { UsageColor } from '$lib/types';

  interface Props {
    percent: number;
    color: UsageColor;
  }

  let { percent, color }: Props = $props();

  const colorMap = {
    green: '#22c55e',
    orange: '#f59e0b',
    red: '#ef4444'
  };
</script>

<div class="usage-bar-container">
  <div class="usage-bar">
    <div
      class="usage-bar-fill"
      style="width: {Math.min(percent, 100)}%; background-color: {colorMap[color]};"
    ></div>
  </div>
  <span class="usage-percent" style="color: {colorMap[color]};">{percent}%</span>
</div>

<style>
  .usage-bar-container {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .usage-bar {
    flex: 1;
    height: 8px;
    background-color: #3f3f46;
    border-radius: 4px;
    overflow: hidden;
  }

  .usage-bar-fill {
    height: 100%;
    border-radius: 4px;
    transition: width 0.3s ease;
  }

  .usage-percent {
    font-size: 12px;
    font-weight: 600;
    min-width: 40px;
    text-align: right;
  }

  @media (prefers-color-scheme: light) {
    .usage-bar {
      background-color: #e4e4e7;
    }
  }
</style>
