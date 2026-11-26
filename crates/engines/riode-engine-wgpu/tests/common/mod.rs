// Responsibility: Shared headless GPU helpers for repaint regression tests.

#![allow(dead_code, unreachable_pub)]

use riode::foundation::{Color, DamageRegion, Point, ResolvedRect};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 200;
pub const BASE: u32 = 0x202020;

pub fn renderer() -> (WgpuRenderer, ReadbackBuffer) {
    let gpu = pollster::block_on(WgpuContext::init_headless(WIDTH, HEIGHT))
        .expect("headless WGPU context");
    (WgpuRenderer::new(gpu), ReadbackBuffer::new())
}

pub fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32));
    damage
}

pub fn paint(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(BASE), damage)
        .expect("render");
    readback.readback_rgba8(&renderer.gpu()).expect("readback")
}

pub fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

/// Asserts no pixel changed, or — when `ignore` is given — that none changed
/// outside the area the frame legitimately repainted.
pub fn assert_stable(first: &[u8], second: &[u8], ignore: Option<ResolvedRect>, what: &str) {
    let mut worst = (0i32, 0usize, 0usize);
    let mut differing = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            let center = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            if ignore.is_some_and(|rect| rect.contains(center)) {
                continue;
            }
            let a = pixel(first, x, y);
            let b = pixel(second, x, y);
            if a != b {
                differing += 1;
                let delta = (0..4)
                    .map(|i| (b[i] as i32 - a[i] as i32).abs())
                    .max()
                    .unwrap_or(0);
                if delta > worst.0 {
                    worst = (delta, x, y);
                }
            }
        }
    }
    assert!(
        differing == 0,
        "{what}: repaint changed {differing} px; worst at ({},{}) {:?} -> {:?}",
        worst.1,
        worst.2,
        pixel(first, worst.1, worst.2),
        pixel(second, worst.1, worst.2),
    );
}
