// Responsibility: UI component library exporting the hot-reloadable root entry point for the lab demo.

pub mod content;
pub mod labs;
pub mod view;

pub use view::Page;

riode::define_hot_ui!(Page);
