// Responsibility: Minimal reactive-engine probe — one driver per row.
//
// Row 1: frame-clock ticker → Computed → scroll_offset binding (the drift-row
//        mechanism). Must glide continuously.
// Row 2: use_interval timer → Signal → scroll_offset binding (the auto-scroll
//        mechanism). Must jump every 0.5 s.
// Row 3: frame-clock → Computed<String> → text content binding. The digits
//        must count up (the full signal→string→glyph path).
// Row 4: use_interval + ScrollHandle.scroll_by (the row-4 auto-scroll of the
//        scroll demo, minus VirtualScrollView). Must scroll on its own with
//        visible rows moving under the thumb.

use riode::prelude::*;
use riode_shader::Fill;

const LABEL: u32 = 0x8A8F98;
const TRACK: u32 = 0x1A1B1E;
const CUBE: u32 = 0x7BD88F;
const MOVER: u32 = 0x6FA8DC;
const INK: u32 = 0xE8EAED;

#[component]
pub fn Page() -> impl IntoElement {
    // Row 1 driver: triangular bounce wave, period 2 s.
    let clock = use_frame_clock();
    let bounce = clock.map(|secs: f64| {
        let phase = (secs % 2.0) / 2.0;
        let tri = if phase < 0.5 {
            phase * 2.0
        } else {
            2.0 - phase * 2.0
        };
        (tri * 148.0) as f32
    });

    // Row 2 driver: a signal stepped by the interval timer.
    let step = use_signal(0.0f32);
    {
        use_interval(0.5, move || {
            step.update(|v| *v = (*v + 24.0) % 240.0);
        });
    }

    // Row 3 driver: the same clock as a string readout.
    let readout = use_frame_clock().map(|secs| format!("{secs:07.3}"));

    // Row 4 driver: the scroll-demo's exact auto-scroll loop.
    let sc = use_scroll(0.0);
    let dir = use_signal(1.0f32);
    {
        let sc = sc.clone();
        let dir = dir;
        use_interval(1.0 / 120.0, move || {
            let (cur, max) = (sc.offset.get(), sc.max.get());
            if cur >= max {
                dir.set(-1.0);
            } else if cur <= 0.0 {
                dir.set(1.0);
            }
            sc.scroll_by(dir.get() * 2.0);
        });
    }

    view! {
        <g col w="fill" h="fill" p=20 gap=14>

            <text s=12 color={LABEL}>"R1 · frame clock → bounce"</text>
            <g w="fill" h=180 material={Fill::solid(TRACK)}>
                <g absolute scroll_offset_y={bounce} w="fill">
                    <g w=56 h=28 material={Fill::solid(CUBE)} />
                </g>
            </g>

            <text s=12 color={LABEL}>"R2 · interval → step"</text>
            <g w="fill" h=40 material={Fill::solid(TRACK)}>
                <g absolute scroll_offset_x={step} w="fill">
                    <g w=24 h=24 material={Fill::solid(MOVER)} />
                </g>
            </g>

            <text s=12 color={LABEL}>"R3 · clock → text string"</text>
            <text s=20 color={INK}>{readout}</text>

            <text s=12 color={LABEL}>"R4 · interval → scroll_by"</text>
            <g w="fill" h=140 material={Fill::solid(TRACK)}>
                <ScrollView
                    width="fill"
                    height="fill"
                    handle={sc}
                    thumb_fill={Fill::solid(0x3D4148)}
                >
                    <g col w="fill" gap=4 h=476>
                        {rows()}
                    </g>
                </ScrollView>
            </g>

        </g>
    }
}

fn rows() -> Vec<riode::dsl::Element> {
    (0..12usize)
        .map(|i| {
            let label = format!("scroll row {i:02}");
            view! {
                <g w="fill" h=36 material={
                    Fill::solid(if i % 2 == 0 { 0xEDEFF3 } else { 0xE2E5EC })
                }>
                    <text s=14 color={0x14161A}>{label}</text>
                </g>
            }
        })
        .map(|el| el.into_element())
        .collect()
}
