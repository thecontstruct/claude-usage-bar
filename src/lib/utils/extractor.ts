// JavaScript code to be injected into the Claude usage page
// This extracts usage data from the DOM at claude.ai/settings/usage

export const extractorScript = `
(function() {
  const data = {
    sessionPercent: null,
    sessionResetTime: null,
    weeklyAllModelsPercent: null,
    weeklyAllModelsReset: null,
    weeklySonnetPercent: null,
    weeklySonnetReset: null,
    extraSpent: null,
    extraLimit: null,
    extraBalance: null,
    extraPercent: null,
    extraReset: null,
  };

  // Helper to find a section by its text content
  function findSectionByText(text) {
    const allElements = document.querySelectorAll('*');
    for (const el of allElements) {
      if (el.childNodes.length === 1 &&
          el.textContent &&
          el.textContent.trim() === text) {
        // Find the parent container that holds the full section
        let parent = el.parentElement;
        for (let i = 0; i < 5 && parent; i++) {
          if (parent.textContent && parent.textContent.includes('%')) {
            return parent;
          }
          parent = parent.parentElement;
        }
        return el.parentElement?.parentElement;
      }
    }
    return null;
  }

  // Extract percentage from text like "43% used"
  function extractPercent(container) {
    if (!container) return null;
    const text = container.textContent || '';
    const match = text.match(/(\\d+)%\\s*used/);
    return match ? parseInt(match[1], 10) : null;
  }

  // Extract reset time from text like "Resets in 1 hr 57 min" or "Resets Thu 11:00 AM"
  function extractResetTime(container) {
    if (!container) return null;
    const text = container.textContent || '';
    const match = text.match(/Resets?\\s+(?:in\\s+)?([^\\n]+)/i);
    if (match) {
      // Clean up the extracted time
      let time = match[1].trim();
      // Remove any trailing content after common patterns
      time = time.replace(/\\s*(\\d+%|used|Learn more).*$/i, '').trim();
      return time;
    }
    return null;
  }

  // Extract currency value
  function extractCurrency(text, pattern) {
    const match = text.match(pattern);
    return match ? parseFloat(match[1]) : null;
  }

  // Current session - look for "Current session" text
  const sessionSection = findSectionByText('Current session');
  if (sessionSection) {
    data.sessionPercent = extractPercent(sessionSection);
    data.sessionResetTime = extractResetTime(sessionSection);
  }

  // Weekly - All models
  const allModelsSection = findSectionByText('All models');
  if (allModelsSection) {
    data.weeklyAllModelsPercent = extractPercent(allModelsSection);
    data.weeklyAllModelsReset = extractResetTime(allModelsSection);
  }

  // Weekly - Sonnet only
  const sonnetSection = findSectionByText('Sonnet only');
  if (sonnetSection) {
    data.weeklySonnetPercent = extractPercent(sonnetSection);
    data.weeklySonnetReset = extractResetTime(sonnetSection);
  }

  // Extra usage section
  const extraSection = findSectionByText('Extra usage');
  if (extraSection) {
    const extraText = extraSection.textContent || '';
    data.extraPercent = extractPercent(extraSection);
    data.extraReset = extractResetTime(extraSection);

    // Extract spent amount (e.g., "€3.01 spent")
    data.extraSpent = extractCurrency(extraText, /[€$£](\\d+\\.?\\d*)\\s*spent/);

    // Extract limit (e.g., "€20" near "Monthly spending limit")
    const limitMatch = extraText.match(/[€$£](\\d+).*Monthly spending limit/);
    data.extraLimit = limitMatch ? parseFloat(limitMatch[1]) : null;

    // Extract balance (e.g., "€27.11" near "Current balance")
    const balanceMatch = extraText.match(/[€$£](\\d+\\.?\\d*).*Current balance/);
    data.extraBalance = balanceMatch ? parseFloat(balanceMatch[1]) : null;
  }

  return JSON.stringify(data);
})();
`;

export interface ExtractedData {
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
}

export function parseExtractedData(jsonString: string): ExtractedData | null {
  try {
    return JSON.parse(jsonString) as ExtractedData;
  } catch {
    return null;
  }
}
