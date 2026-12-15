// Responsibility: Guards that a scene of differently sized layers does not reallocate its targets every frame.

//! What this proves: eight frosted cards, eight sizes, all at depth 0.
//!
//! Slots used to *be* the nesting depth, so every root layer took slot 0 and each card's region
//! size rebuilt that texture on the card before it. A dozen differently sized cards therefore
//! reallocated a GPU texture (with its five views and its bind groups) a dozen times a frame,
//! which no amount of caching elsewhere can hide. Targets are now chosen by the size they
//! already have, so after the first frame a static scene asks for nothing.
//!
//! Both counters are asserted, because both are what reallocation costs: `target_rebuilds` for
//! the texture, `bind_groups` for the groups that name its views (the cache from D1 can only hit
//! if the views survive).

mod common;

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{set_encode_census_enabled, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;
const CARDS: usize = 8;
/// Frames rendered: the first allocates, the rest must reuse.
const FRAMES: usize = 4;

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
    );
    damage
}

/// A card of its own size, in its own place: nothing about two of these matches.
fn card(index: usize) -> ResolvedRect {
    let column = (index % 4) as f32;
    let row = (index / 4) as f32;
    ResolvedRect::builder()
        .x(4.0 + column * 78.0)
        .y(4.0 + row * 96.0)
        .width(40.0 + index as f32 * 3.0)
        .height(30.0 + index as f32 * 4.0)
        .build()
}

fn scene() -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: viewport,
        extent: viewport,
        paint: LayerPaint {
            surface: Some(Fill::solid(0x11131C).into()),
            ..LayerPaint::default()
        },
    });
    for index in 0..CARDS {
        let rect = card(index);
        chunk.push(SceneCommand::BeginLayer {
            id: LayerId(index as u64 + 1),
            rect,
            extent: rect,
            paint: LayerPaint {
                composite: Some(common::frost()),
                ..LayerPaint::default()
            },
        });
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::builder()
                .x(rect.x + 6.0)
                .y(rect.y + 6.0)
                .width(rect.width - 12.0)
                .height(10.0)
                .build(),
            extent: ResolvedRect::builder()
                .x(rect.x + 6.0)
                .y(rect.y + 6.0)
                .width(rect.width - 12.0)
                .height(10.0)
                .build(),
            paint: LayerPaint {
                surface: Some(Fill::solid(0xF2F4FF).into()),
                ..LayerPaint::default()
            },
        });
        chunk.push(SceneCommand::EndLayer {
            id: LayerId(index as u64 + 1),
        });
    }
    scene.push_chunk(chunk);
    scene
}

#[test]
fn differently_sized_layers_keep_their_targets_across_frames() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        set_encode_census_enabled(true);
        let scene = scene();
        for frame in 0..FRAMES {
            renderer
                .render_scene_offscreen(&scene, Color::hex(0x000000), &full_damage())
                .expect("render");
            let census = renderer
                .last_encode_census()
                .unwrap_or_else(|| panic!("frame {frame} produced no census"));
            assert_eq!(
                census.target_rebuilds, 0,
                "frame {frame} reallocated {} targets for {CARDS} differently sized cards; \
                 a slot is being chosen by depth rather than by size",
                census.target_rebuilds
            );
            // The first frame has nothing to reuse: it allocates the slots and builds the groups
            // that name their views. Every frame after it must find both already there.
            if frame > 0 {
                assert_eq!(
                    census.bind_groups, 0,
                    "frame {frame} rebuilt {} bind groups: the target views they name did not \
                     survive the frame",
                    census.bind_groups
                );
            }
        }
    });
}
