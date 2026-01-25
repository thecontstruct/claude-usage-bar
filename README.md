# Claude Usage Bar

A menu bar app that displays your Claude usage in real-time.

<div align="center"><img src="screenshot.png" width="400" /></div>

## Features

- Specifically designed for Claude Pro and Max usage tracking
- Shows current session usage percentage in the menu bar
- Displays weekly usage limits (all models and Sonnet-only)
- Shows extra usage spending and remaining balance
- Color-coded icon: green (< 80%), orange (80-95%), red (> 95%)
- Native notifications at 80% and 95% usage thresholds
- Auto-refresh every 5 minutes (with manual refresh option)
- Optional auto-start on login

Unlike other usage trackers, this app loads the actual "Claude usage" web page under the hood to get accurate usage data.

## Installation

Download the latest release for your platform from the [Releases](https://github.com/mnapoli/claude-usage-bar/releases) page.

### macOS

1. Download `claude-usage-bar_x.x.x_aarch64.dmg` (Apple Silicon) or `claude-usage-bar_x.x.x_x64.dmg` (Intel)
2. Open the `.dmg` and drag the app to Applications
3. On first launch, right-click the app and select "Open" to bypass Gatekeeper

### Windows

1. Download `claude-usage-bar_x.x.x_x64-setup.exe`
2. Run the installer

### Linux

1. Download `claude-usage-bar_x.x.x_amd64.deb` (Debian/Ubuntu) or `claude-usage-bar_x.x.x_amd64.AppImage`
2. Install the package or run the AppImage

## Building from source

### Prerequisites

- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/)
- Platform-specific dependencies: see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

### Build

```bash
npm install
npm run tauri build
```

The built app will be in `src-tauri/target/release/bundle/`.

## How it works

The app opens a hidden browser window to log into claude.ai and scrapes usage data from the settings page. Your credentials are handled by the browser and are never stored or transmitted by the app.
