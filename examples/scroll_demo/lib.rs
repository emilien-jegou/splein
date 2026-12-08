// Responsibility: UI component library exporting the hot-reloadable root entry point.

pub mod autoscroll;
pub mod chrome;
pub mod drag_rows;
pub mod live_text;
pub mod dialog;
pub mod reveal;
pub mod rows;
pub mod selection;
pub mod tiles;
pub mod windowed;
pub mod view;

pub use view::Page;

// Emits `riode_component_root` and `riode_hot_version` for dynamic library loading
riode::define_hot_ui!(Page);
