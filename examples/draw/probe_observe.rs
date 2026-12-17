// Responsibility: What the draw probe *reads* off a frame — the boxes, the scene's path ops, and the
// dot grid's lattice — with no input and no assertion of its own.

//! The half of the probe that only looks. Kept apart from `probe.rs` because a file is a budget: the
//! driver is the sequence of interactions and the claims about them, and this is the answering side —
//! four queries over the tree and the compiled scene that any of those claims can ask.

use riode::runtime::Engine;

/// Every path op in the compiled scene — one per path in an SVG document.
pub fn path_ops(engine: &Engine) -> usize {
    engine
        .scene()
        .iter()
        .map(|chunk| {
            chunk
                .commands
                .iter()
                .filter(|command| matches!(command, riode::scene::SceneCommand::DrawPath { .. }))
                .count()
        })
        .sum()
}

/// How many child nodes a keyed view holds — one per row of a list.
pub fn children(engine: &Engine, key: &str) -> usize {
    let Some(id) = engine.nodes().id(key) else {
        return 0;
    };
    engine
        .nodes()
        .with_arena(|arena, _| arena.children(id).len())
}

/// Where the dot grid's lattice sits, read from the scene the frame will draw.
///
/// The grid is one quad whose fragment shader holds the dots, so there is no geometry to measure and
/// no box that moves: the pan is entirely in the mask stage's lanes, and the scene command is the
/// only place it can be observed without a GPU. `offset` is logical px from the quad's centre, which
/// is the viewport's centre — the same quantity `grid::lattice` computes from the camera.
pub fn grid_offset(engine: &Engine) -> Option<(f32, f32)> {
    use riode::foundation::{concrete, Geo, Pass};
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            let (riode::scene::SceneCommand::DrawSurface { rect, paint, .. }
            | riode::scene::SceneCommand::BeginLayer { rect, paint, .. }) = command
            else {
                continue;
            };
            let Some(mask) = paint.mask.as_ref().filter(|mask| !mask.is_empty()) else {
                continue;
            };
            let pass = &mask.stages()[0].pass;
            let dots = concrete::<riode::paint::MaskDots>(&**pass)?;
            let geo = Geo::new([rect.width, rect.height], [0.0; 4], 0.0);
            let mut lanes = [0.0f32; 4];
            Pass::params(dots, &geo, &mut lanes);
            return Some((lanes[2], lanes[3]));
        }
    }
    None
}

/// Whether two viewport coordinates agree to half a pixel.
pub fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

/// The first shape's *projected* box, read off the tree.
///
/// The shapes' rows are all keyed `mark`, so the key names no row in particular; the plane's first
/// child is how the probe names one node. The plane itself is `world`.
pub fn first_mark(engine: &Engine) -> Option<riode::foundation::geometry::ResolvedRect> {
    let plane = engine.nodes().id("world")?;
    let shape = engine
        .nodes()
        .with_arena(|arena, _| arena.children(plane).first().copied())?;
    Some(
        engine
            .nodes()
            .with_arena(|arena, _| arena.node_absolute_layout_rect(shape)),
    )
}
