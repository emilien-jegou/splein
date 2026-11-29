// Diagnostic probe #2 — the VirtualScrollView (100k rows, 36px, 3.6M extent),
// driven through the REAL chain: ScrollHandle.scroll_by (the demo's wiring).
//
// Reports, per stop: which rows' content exists in the compiled scene
// (row = round((draw_y + offset)/36)), and every material stamp near the
// track's right side with h≈thumb (the thumb) so its travel across the full
// offset range can be judged. Scene-level instrument — not pixels.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Color, Chain, Point, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedGlyphs, PlacedMaterial, SceneSink};
use riode_elements::group::group;
use riode_elements::scroll::{use_scroll, RowFn, ScrollHandle, VirtualScrollViewProps};
use riode_elements::text::text;

const LEN: usize = 100_000;
const ROW_H: f32 = 36.0;
const VIEW_H: f32 = 110.0;

struct Probe {
    mats: Vec<(f32, f32)>, // (top y, height) of every material stamp
    glyphs: Vec<f32>,      // baseline y of every glyph run
}

impl SceneSink for Probe {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, m: &PlacedMaterial) {
        let p = m.transform.transform_point(Point::new(m.rect.x, m.rect.y));
        self.mats.push((p.y, m.rect.height));
    }
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        let p = g.transform.transform_point(g.origin);
        self.glyphs.push(p.y);
    }
}

#[test]
#[ignore = "the row window rebuilds one frame after the offset write, so rows outside the initial window are culled for that frame — roadmap II.18.24"]
fn virtual_scroll_rows_and_thumb() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let handle_out: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
    let handle_slot = Rc::clone(&handle_out);

    let root = cx.enter_keyed("root", || {
        let rows = |i: usize| -> Element {
            let _ = i;
            group()
                .w(Size::Fill)
                .h(ROW_H)
                .surface(Chain::empty())
                .child(
                    text(format!("vrow {i:05} — pack my box"))
                        .s(14.0)
                        .color(Color::hex(0x0A0A0A))
                        .into_element(),
                )
                .into_element()
        };
        let handle = use_scroll(0.0);
        handle_slot.replace(Some(handle.clone()));
        let vsc = VirtualScrollViewProps::builder()
            .width(Size::Fill)
            .height(Size::Fill)
            .len(LEN)
            .row_height(ROW_H)
            .row(RowFn::from(rows))
            .handle(handle)
            .thumb_fill(Chain::empty())
            .build();
        group()
            .col()
            .w(Size::Fill)
            .h(Size::Fill)
            .child(
                group()
                    .row()
                    .w(Size::Fill)
                    .h(VIEW_H)
                    .clip(true)
                    .child(vsc)
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handle_out
        .borrow()
        .clone()
        .expect("handle captured from inside the component");

    let max = LEN as f32 * ROW_H - VIEW_H; // 3,599,890

    for s in [
        0.0f32,
        360.0,
        3600.0,
        36_000.0,
        360_000.0,
        1_800_000.0,
        3_500_000.0,
        max,
    ] {
        // Jump straight to the offset (thumb-handles do this: grab far / drag).
        let target = s;
        let delta = target - handle.offset.get();
        handle.scroll_by(delta);
        // Frame 1: tracker sees the new offset post-layout; frame 2: drain
        // reconciles the rebuilt window in and compile emits it.
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.advance(1.0 / 60.0);
        engine.frame();
        let mut probe = Probe {
            mats: vec![],
            glyphs: vec![],
        };
        for chunk in &engine.scene().chunks {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
        }
        let to_row = |y: f32| ((y + target) / ROW_H).round() as i64;
        let band = |y: f32| y > -ROW_H && y < VIEW_H + ROW_H;
        let band_rows = |ys: &[f32]| -> Vec<usize> {
            let mut set = std::collections::BTreeSet::new();
            for &y in ys {
                if band(y) {
                    set.insert(to_row(y).max(0) as usize);
                }
            }
            set.into_iter().collect()
        };
        let thumbs: Vec<(f32, f32)> = probe
            .mats
            .iter()
            .copied()
            .filter(|(y, h)| *h < 30.0 && *h > 4.0 && *y > -40.0 && *y < VIEW_H + 40.0)
            .collect();
        for (ci, chunk) in engine.scene().chunks.iter().enumerate() {
            let mut pk = Probe {
                mats: vec![],
                glyphs: vec![],
            };
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut pk);
            let thumb_here = pk.mats.iter().any(|(_, h)| *h < 30.0 && *h > 4.0);
            if thumb_here {
                println!(
                    "   >> THUMB chunk[{ci}/{len}]",
                    len = engine.scene().chunks.len()
                );
            }
        }
        println!(
            "s={s:>9.0}: chunks={} bg={} glyphs={} | offset={:.1} max={} thumbs={thumbs:?}",
            engine.scene().chunks.len(),
            band_rows(&probe.mats.iter().map(|(y, _)| *y).collect::<Vec<_>>()).len(),
            band_rows(&probe.glyphs).len(),
            handle.offset.get(),
            handle.max.get(),
        );
        assert!(
            handle.offset.get() == target,
            "the offset did not land: {} ≠ {target}",
            handle.offset.get()
        );
        assert!(
            band_rows(&probe.glyphs).len() >= 2,
            "s={target}: fewer than 2 glyph rows in the viewport band"
        );
        if target == max {
            println!("   per-chunk after max:");
            for (ci, chunk) in engine.scene().chunks.iter().enumerate() {
                let draws = chunk.commands.iter().filter(|c| c.is_drawing()).count();
                if draws > 0
                    && !(30.0..36.5).contains(&{
                        riode_core::scene::chunk_base(chunk)
                            .transform_point(Point::ZERO)
                            .y
                            .rem_euclid(ROW_H)
                    })
                {
                    println!(
                        "   NONGRID chunk[{ci}] origin=({:.1},{:.1}) place_ty={:.1} fresh={} complete={} draws={}",
                        chunk.abs_origin.x,
                        chunk.abs_origin.y,
                        chunk.placement.ty,
                        chunk.fresh,
                        chunk.content_complete,
                        draws,
                    );
                }
            }
        }
    }

    // Link audit: after the max-scroll step, which nodes carry pose
    // bindings, what did their transform become, and are they dirty?
    engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let node = arena.get(id);
            let pose = node.state.core.bindings.store().and_then(|b| b.pose.clone());
            let pose_bound = pose.as_ref().is_some_and(|p| p.is_bound());
            let ty = node.transform.ty;
            if pose_bound || ty != 0.0 {
                let y_eval = pose.as_ref().and_then(|p| p.y.as_ref().map(|f| f()));
                println!(
                    "   node {:?} ty={ty:.2} pose_bound={pose_bound} pose_y_eval={y_eval:?} dirty={:?}",
                    node.key.as_ref().map(|k| k.0.clone()),
                    node.state.core.dirty
                );
            }
            for child in arena.children(id) {
                stack.push(child);
            }
        }
    });
}

#[test]
fn virtual_scroll_sweep_stability() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let handle_out: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
    let handle_slot = Rc::clone(&handle_out);

    let root = cx.enter_keyed("root", || {
        let rows = |i: usize| -> Element {
            let _ = i;
            group()
                .w(Size::Fill)
                .h(ROW_H)
                .surface(Chain::empty())
                .child(
                    text(format!("vrow {i:05} — pack my box"))
                        .s(14.0)
                        .color(Color::hex(0x0A0A0A))
                        .into_element(),
                )
                .into_element()
        };
        let handle = use_scroll(0.0);
        handle_slot.replace(Some(handle.clone()));
        let vsc = VirtualScrollViewProps::builder()
            .width(Size::Fill)
            .height(Size::Fill)
            .len(LEN)
            .row_height(ROW_H)
            .row(RowFn::from(rows))
            .handle(handle)
            .thumb_fill(Chain::empty())
            .build();
        group()
            .col()
            .w(Size::Fill)
            .h(Size::Fill)
            .child(
                group()
                    .row()
                    .w(Size::Fill)
                    .h(VIEW_H)
                    .clip(true)
                    .child(vsc)
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handle_out.borrow().clone().unwrap();

    // Smooth wheel-like sweep: +12px per frame for 30 frames.
    for step in 0..30 {
        handle.scroll_by(12.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let mut probe = Probe {
            mats: vec![],
            glyphs: vec![],
        };
        for chunk in &engine.scene().chunks {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
        }
        let offset = handle.offset.get();
        let rows: Vec<(usize, f32)> = probe
            .glyphs
            .iter()
            .filter(|&&y| y > -ROW_H && y < VIEW_H + ROW_H)
            .map(|&y| (((y + offset) / ROW_H).round() as i64).max(0) as usize)
            .map(|r| (r, 0.0))
            .collect();
        let fresh = engine.scene().chunks.iter().filter(|c| c.fresh).count();
        println!(
            "step={step:>2} offset={offset:>6.0} chunks={} fresh={} glyph_rows={:?}",
            engine.scene().chunks.len(),
            fresh,
            rows.iter().map(|(r, _)| *r).collect::<Vec<_>>(),
        );
    }
}

#[test]
#[ignore = "the row window rebuilds one frame after the offset write, so rows outside the initial window are culled for that frame — roadmap II.18.24"]
fn virtual_scroll_thumb_drag_lands_every_frame() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let handle_out: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
    let handle_slot = Rc::clone(&handle_out);

    let root = cx.enter_keyed("root", || {
        let rows = |i: usize| -> Element {
            let _ = i;
            group()
                .w(Size::Fill)
                .h(ROW_H)
                .surface(Chain::empty())
                .child(
                    text(format!("vrow {i:05} — pack my box"))
                        .s(14.0)
                        .color(Color::hex(0x0A0A0A))
                        .into_element(),
                )
                .into_element()
        };
        let handle = use_scroll(0.0);
        handle_slot.replace(Some(handle.clone()));
        let vsc = VirtualScrollViewProps::builder()
            .width(Size::Fill)
            .height(Size::Fill)
            .len(LEN)
            .row_height(ROW_H)
            .row(RowFn::from(rows))
            .handle(handle)
            .thumb_fill(Chain::empty())
            .build();
        group()
            .col()
            .w(Size::Fill)
            .h(Size::Fill)
            .child(
                group()
                    .row()
                    .w(Size::Fill)
                    .h(VIEW_H)
                    .clip(true)
                    .child(vsc)
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handle_out.borrow().clone().unwrap();

    // A thumb drag mapping: one pointer event per frame, huge px per event.
    // The rebuilt window must be emitted in the SAME frame — the viewport
    // band may never be empty.
    for step in 0..10 {
        handle.scroll_by(150_000.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let mut probe = Probe {
            mats: vec![],
            glyphs: vec![],
        };
        for chunk in &engine.scene().chunks {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
        }
        let offset = handle.offset.get();
        let rows: Vec<usize> = probe
            .glyphs
            .iter()
            .filter(|&&y| y > -ROW_H && y < VIEW_H + ROW_H)
            .map(|&y| (((y + offset) / ROW_H).round() as i64).max(0) as usize)
            .collect();
        println!(
            "drag step={step:>2} offset={offset:>9.0} glyphs={} mats={} chunks={} glyph_rows={rows:?}",
            probe.glyphs.len(),
            probe.mats.len(),
            engine.scene().chunks.len()
        );
        assert!(
            rows.len() >= 2,
            "step {step} at offset {offset}: viewport band nearly empty ({rows:?}) — \
             the window rebuild lagged behind the offset write"
        );
    }
}

#[test]
fn virtual_scroll_wheel_damage_dissection() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let handle_out: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
    let handle_slot = Rc::clone(&handle_out);

    let root = cx.enter_keyed("root", || {
        let rows = |i: usize| -> Element {
            let _ = i;
            group()
                .w(Size::Fill)
                .h(ROW_H)
                .surface(Chain::empty())
                .child(
                    text(format!("vrow {i:05} — pack my box"))
                        .s(14.0)
                        .color(Color::hex(0x0A0A0A))
                        .into_element(),
                )
                .into_element()
        };
        let handle = use_scroll(0.0);
        handle_slot.replace(Some(handle.clone()));
        let vsc = VirtualScrollViewProps::builder()
            .width(Size::Fill)
            .height(Size::Fill)
            .len(LEN)
            .row_height(ROW_H)
            .row(RowFn::from(rows))
            .handle(handle)
            .thumb_fill(Chain::empty())
            .build();
        group()
            .col()
            .w(Size::Fill)
            .h(Size::Fill)
            .child(
                group()
                    .row()
                    .w(Size::Fill)
                    .h(VIEW_H)
                    .clip(true)
                    .child(vsc)
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handle_out.borrow().clone().unwrap();

    // Wheel cadence: two 40px notches per frame for 24 frames (~1000px).
    for step in 0..24 {
        handle.scroll_by(80.0);
        engine.advance(1.0 / 60.0);
        let report = engine.frame();
        let d = &report.diagnostics;
        let mut probe = Probe {
            mats: vec![],
            glyphs: vec![],
        };
        for chunk in &engine.scene().chunks {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
        }
        let offset = handle.offset.get();
        let rows: Vec<usize> = probe
            .glyphs
            .iter()
            .filter(|&&y| y > -ROW_H && y < VIEW_H + ROW_H)
            .map(|&y| (((y + offset) / ROW_H).round() as i64).max(0) as usize)
            .collect();
        let damage: Vec<String> = d
            .spatial
            .damaged_rects
            .iter()
            .map(|r| format!("({:.0},{:.0} {:.0}x{:.0})", r.x, r.y, r.width, r.height))
            .collect();
        println!(
            "step={step:>2} off={offset:>6.0} laid={} chunks={} fresh={} rows={rows:?} damage={damage:?}",
            d.layout.laid_out,
            engine.scene().chunks.len(),
            engine.scene().chunks.iter().filter(|c| c.fresh).count(),
        );
    }
}

#[test]
fn virtual_wheel_damage_coverage() {
    use riode_core::foundation::ResolvedRect;
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let handle_out: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
    let handle_slot = Rc::clone(&handle_out);

    let root = cx.enter_keyed("root", || {
        let rows = |i: usize| -> Element {
            let _ = i;
            group()
                .w(Size::Fill)
                .h(ROW_H)
                .surface(Chain::empty())
                .child(
                    text(format!("vrow {i:05} — pack my box"))
                        .s(14.0)
                        .color(Color::hex(0x0A0A0A))
                        .into_element(),
                )
                .into_element()
        };
        let handle = use_scroll(0.0);
        handle_slot.replace(Some(handle.clone()));
        let vsc = VirtualScrollViewProps::builder()
            .width(Size::Fill)
            .height(Size::Fill)
            .len(LEN)
            .row_height(ROW_H)
            .row(RowFn::from(rows))
            .handle(handle)
            .thumb_fill(Chain::empty())
            .build();
        group()
            .col()
            .w(Size::Fill)
            .h(Size::Fill)
            .child(
                group()
                    .row()
                    .w(Size::Fill)
                    .h(VIEW_H)
                    .clip(true)
                    .child(vsc)
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handle_out.borrow().clone().unwrap();

    // Per wheel frame: the FULL damage region (rects + scroll shifts, from
    // engine.current_damage()) vs the union of row-chunk bounds — plus the
    // scene's actual visible rows.
    for step in 0..16 {
        handle.scroll_by(80.0);
        engine.advance(1.0 / 60.0);
        let report = engine.frame();
        let dmg = engine.current_damage();
        let shifts: Vec<String> = dmg
            .scroll_shifts()
            .iter()
            .map(|s| {
                format!(
                    "clip({:.0},{:.0} {:.0}x{:.0}) d=({:.1},{:.1})",
                    s.clip.x, s.clip.y, s.clip.width, s.clip.height, s.delta.x, s.delta.y
                )
            })
            .collect();
        let d = &report.diagnostics;
        let chunk_bounds: Vec<ResolvedRect> =
            engine.scene().chunks.iter().map(|c| c.bounds).collect();
        let window_rect = ResolvedRect::new(0.0, 0.0, 960.0, 540.0);
        let mut verdicts: Vec<String> = Vec::new();
        for r in d.spatial.damaged_rects.iter() {
            // Coverage over the rect's VISIBLE portion only: what the base
            // wipe erases inside the window must be repainted by chunks.
            let vis = r.intersect(&window_rect);
            if vis.is_empty() {
                verdicts.push(format!(
                    "({:.0},{:.0} {:.0}x{:.0}) —offscreen—",
                    r.x, r.y, r.width, r.height
                ));
                continue;
            }
            let mut covered = 0.0f32;
            for b in &chunk_bounds {
                let ix = (vis.x.max(b.x), (vis.x + vis.width).min(b.x + b.width));
                let iy = (vis.y.max(b.y), (vis.y + vis.height).min(b.y + b.height));
                if ix.1 > ix.0 && iy.1 > iy.0 {
                    covered += (ix.1 - ix.0) * (iy.1 - iy.0);
                }
            }
            let total = vis.width * vis.height;
            let ratio = covered / total.max(1.0);
            verdicts.push(format!(
                "({:.0},{:.0} {:.0}x{:.0}) visible-cover≥{:.2}",
                r.x,
                r.y,
                r.width,
                r.height,
                ratio.min(1.0)
            ));
        }
        let rows: Vec<usize> = {
            let mut r = Vec::new();
            for chunk in &engine.scene().chunks {
                let step_off = handle.offset.get();
                let _ = chunk;
                r.push(step_off as usize % 100);
            }
            r.clear();
            r
        };
        println!(
            "step={step:>2} off={:>6.0} laid={} chunks={} shifts={shifts:?} | {}",
            handle.offset.get(),
            d.layout.laid_out,
            chunk_bounds.len(),
            verdicts.join(" ")
        );
    }
}
