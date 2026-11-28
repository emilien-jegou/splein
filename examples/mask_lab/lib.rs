// Responsibility: Mounts the mask lab's page; the tiles themselves live in `view`.

pub mod view;

pub use view::Page;

riode::define_hot_ui!(Page);
