.PHONY: install

install:
	npm run tauri build -- --bundles app
	-pkill -x claude-usage-bar
	rm -rf /Applications/claude-usage-bar.app
	cp -R src-tauri/target/release/bundle/macos/claude-usage-bar.app /Applications/
	open /Applications/claude-usage-bar.app
