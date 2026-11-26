#[path = "../common/motion_ui.rs"]
mod motion_ui;

pub mod view;

pub use view::Page;

riode::define_hot_ui!(view::Page);
