// Responsibility: Declarative UI view showcasing build-time image and SVG asset compilation.

use riode::dsl::GroupElement;
use riode::prelude::*;
use riode::paint::props::{fill, squircle};

#[component(name = "images_demo::Page")]
pub fn Page() -> GroupElement {
    view! {
        <col
            w="fill"
            h="fill"
            items="center"
            justify="start"
        >
            // Scales responsively to fill the width while preserving aspect ratio:
            <img
                src="assets/pexels-valentin-ivantsov-2154772556-39599882.jpg"
                absolute=true
                w="fill"
            />

            // SVGs have their natural viewBox dimensions inferred automatically:
            <row
                z=1
                mt=24.0
                gap=8.0
                px=14.0
                py=10.0
                squircle=16.0
                fill="#18181BCC"
                items="center"
                justify="center"
            >
                <svg src="assets/Hugeicons1stBracketCircle.svg" />
                <svg src="assets/Hugeicons3dRotate.svg" />
                <svg src="assets/HugeiconsAbacus.svg" />
                <svg src="assets/HugeiconsAiImage.svg" />
                <svg src="assets/HugeiconsAirplaneTakeOff02.svg" />
                // The same box, drawn from a body instead of a file: `w=`/`h=` are the body's
                // coordinate system (its `viewBox`), so the two paths below are in 24-unit space.
                <svg w=24 h=24 tint=0xE4E4E7>
                    <path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                </svg>
            </row>
        </col>
    }
}
