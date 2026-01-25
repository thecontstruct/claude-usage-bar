# Contributing

## Development setup

### Prerequisites

- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/)
- Platform-specific dependencies: see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

### Getting started

```bash
# Install dependencies
npm install

# Run in development mode
npm run tauri dev
```

### Project structure

- `src/` - SvelteKit frontend (popup UI)
- `src-tauri/` - Rust backend (tray management, browser automation)
- `scripts/` - Build scripts (icon generation)

## Pull requests

1. Fork the repository
2. Create a feature branch (`git checkout -b feature/my-feature`)
3. Commit your changes
4. Push to your fork
5. Open a pull request

Please ensure your code:
- Builds without errors (`npm run tauri build`)
- Follows existing code style
