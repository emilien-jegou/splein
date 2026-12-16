// Responsibility: The draw demo's module graph and hot-reload root.

pub mod art;
pub mod board;
pub mod chrome;
pub mod controls;
pub mod edit;
pub mod grid;
pub mod icons;
pub mod picker;
pub mod selection;
pub mod shapes;
pub mod view;
pub mod world;

pub use view::Page;

riode::define_hot_ui!(Page);
