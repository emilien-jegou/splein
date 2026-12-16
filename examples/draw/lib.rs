// Responsibility: The draw demo's module graph and hot-reload root.

pub mod art;
pub mod board;
pub mod chrome;
pub mod controls;
pub mod edit;
pub mod icons;
pub mod picker;
pub mod shapes;
pub mod view;
pub mod world;

pub use view::Page;

riode::define_hot_ui!(Page);
