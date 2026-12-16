// Responsibility: The demo's icon set — one 24-unit path per mark, drawn by one glyph leaf.

//! Every icon is authored in a 24 × 24 unit box and lands on whatever box the caller gives it, so
//! the stroke weight has to be converted back out of the stretch the vector leaf applies: a path
//! drawn 0..24 in a 14 px box renders one path unit as `14/24` px, and [`Stroke`] is that division
//! written once.

use riode::prelude::*;

/// One mark in the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The sidebar toggle: a panel with its leading column marked.
    Sidebar,
    /// Back, as a chevron.
    Back,
    /// The text tool.
    Text,
    /// The shape tool: two overlapping squares.
    Shapes,
    /// The library tool: a card with a folded corner.
    Library,
    /// The pen tool.
    Pen,
    /// Share: a box with an arrow leaving it.
    Share,
    /// Edit: a pencil inside a rounded square.
    Edit,
    /// The search magnifier.
    Search,
    /// The minus in the zoom bar.
    Minus,
    /// The plus in the zoom bar.
    Plus,
    /// Fit the board to its content: four corner brackets.
    Fit,
    /// Both axes move: the zoom bar's mode mark.
    Axes,
    /// The grid mark in the bottom-right cluster.
    Grid,
    /// Recents.
    Clock,
    /// Shared boards.
    Person,
    /// Favourites.
    Heart,
    /// All boards: a stack of planes.
    Stack,
    /// Recently deleted.
    Trash,
}

impl Icon {
    /// Whether the mark is a filled silhouette rather than a stroked line.
    ///
    /// A filled mark and a stroked one cannot be swapped by changing a width: the heart drawn as an
    /// outline reads as a different icon, so the choice is part of the mark.
    fn filled(self) -> bool {
        matches!(self, Self::Heart)
    }

    /// The path, in a 24 × 24 unit box.
    fn path(self) -> &'static str {
        match self {
            Self::Sidebar => "M 3 5 L 21 5 L 21 19 L 3 19 Z M 9 5 L 9 19",
            Self::Back => "M 15 4 L 7 12 L 15 20",
            Self::Text => "M 4 4 L 20 4 M 12 4 L 12 20 M 8 20 L 16 20",
            Self::Shapes => "M 4 4 L 13 4 L 13 13 L 4 13 Z M 11 11 L 20 11 L 20 20 L 11 20 Z",
            Self::Library => "M 4 6 L 20 6 L 20 18 L 4 18 Z M 4 10 L 20 10",
            Self::Pen => "M 4 20 L 6 14 L 16 4 L 20 8 L 10 18 Z",
            Self::Share => "M 12 3 L 12 15 M 8 7 L 12 3 L 16 7 M 5 13 L 5 20 L 19 20 L 19 13",
            Self::Edit => "M 4 4 L 20 4 L 20 20 L 4 20 Z M 9 15 L 15 9 L 17 11 L 11 17 L 8 17 Z",
            Self::Search => "M 11 4 A 7 7 0 1 0 11 18 A 7 7 0 1 0 11 4 M 16 16 L 21 21",
            Self::Minus => "M 5 12 L 19 12",
            Self::Plus => "M 5 12 L 19 12 M 12 5 L 12 19",
            Self::Fit => "M 4 9 L 4 4 L 9 4 M 15 4 L 20 4 L 20 9 M 20 15 L 20 20 L 15 20 M 9 20 L 4 20 L 4 15",
            Self::Axes => "M 4 12 L 20 12 M 12 4 L 12 20 M 16 8 L 20 12 L 16 16 M 8 16 L 4 12 L 8 8",
            Self::Grid => "M 4 4 L 10 4 L 10 10 L 4 10 Z M 14 4 L 20 4 L 20 10 L 14 10 Z M 4 14 L 10 14 L 10 20 L 4 20 Z M 14 14 L 20 14 L 20 20 L 14 20 Z",
            Self::Clock => "M 12 3 A 9 9 0 1 0 12 21 A 9 9 0 1 0 12 3 M 12 7 L 12 13 L 17 15",
            Self::Person => "M 12 4 A 4 4 0 1 0 12 12 A 4 4 0 1 0 12 4 M 4 21 C 4 16 8 14 12 14 C 16 14 20 16 20 21",
            Self::Stack => "M 12 3 L 21 8 L 12 13 L 3 8 Z M 3 13 L 12 18 L 21 13",
            Self::Heart => "M 12 20 C 4 15 3 10 6 7 C 9 4 12 7 12 9 C 12 7 15 4 18 7 C 21 10 20 15 12 20 Z",
            Self::Trash => "M 4 7 L 20 7 M 9 7 L 9 4 L 15 4 L 15 7 M 6 7 L 7 21 L 17 21 L 18 7",
        }
    }
}

/// A stroke width in path units for a weight stated in pixels.
///
/// The vector leaf stretches a path's own units onto the box it is given, so a width in path units
/// is scaled by `size / 24` on the way to the screen. Stating the weight in pixels and dividing here
/// keeps every mark the same apparent thickness whatever size it is drawn at.
fn stroke(size: f32, weight: f32) -> f32 {
    weight * 24.0 / size
}

/// One icon, drawn at `size` points in `tint`.
#[component]
pub fn Glyph(icon: Icon, size: f32, tint: Color, weight: f32) -> impl IntoElement {
    let d = icon.path();
    if icon.filled() {
        view! {
            <vec w=size h=size d=d fill=tint />
        }
    } else {
        let w = stroke(size, weight);
        view! {
            <vec w=size h=size d=d stroke=(w, tint) />
        }
    }
}
