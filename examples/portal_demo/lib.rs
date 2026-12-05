// Responsibility: Library target of the portal demo, exposing the page and its hot-reload entry.

pub mod view;

pub use view::Page;

riode::define_hot_ui!(Page);
