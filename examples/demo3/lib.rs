pub mod canvas;
pub mod hud;
pub mod icons;
pub mod inspector;
pub mod sidebar;
pub mod view;

pub use view::Page;

riode::define_hot_ui!(view::Page);
