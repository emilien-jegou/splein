// Responsibility: The widget layer's shared defaults — accent ink, muted placeholder ink, focus ring width.

use riode_core::foundation::Color;

/// The toolkit accent, spelled the way the toolkit spells it elsewhere
/// (`Color::hex(0x6366F1)` in the elements' own link colour).
pub const ACCENT: Color = Color::hex(0x6366F1);

/// The placeholder ink: the grey the devtools inspector spells for muted
/// status text (`STATUS = 0x71717A`).
pub const PLACEHOLDER_MUTED: Color = Color::hex(0x71717A);

/// The focus ring's width, in logical px — a hairline, not a beacon.
pub const FOCUS_RING_WIDTH: f32 = 1.0;
