#!/usr/bin/env python3
"""Create tray icons for macOS menu bar app."""

from PIL import Image, ImageDraw

ICONS_DIR = "/Users/matthieu/dev/app/claude-usage-bar/src-tauri/icons"

# Colors for usage levels
COLORS = {
    "green": "#22c55e",
    "orange": "#f59e0b",
    "red": "#ef4444",
}

def create_circle_icon(size, color, output_path):
    """Create a filled circle icon with the given color."""
    # Create transparent background
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Calculate circle bounds with padding
    padding = size // 11  # Small padding from edges
    bounds = (padding, padding, size - padding - 1, size - padding - 1)

    # Draw filled circle
    draw.ellipse(bounds, fill=color)

    # Save
    img.save(output_path, "PNG")
    print(f"Created: {output_path}")

def main():
    for color_name, color_hex in COLORS.items():
        # 22x22 standard resolution
        create_circle_icon(22, color_hex, f"{ICONS_DIR}/tray-{color_name}.png")

        # 44x44 retina (@2x)
        create_circle_icon(44, color_hex, f"{ICONS_DIR}/tray-{color_name}@2x.png")

    print("\nAll tray icons created successfully!")

if __name__ == "__main__":
    main()
