// Responsibility: Floating bottom interactive HUD dock for font inspection and styling.

use riode::prelude::*;
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;

pub fn render_floating_hud() -> Element {
    view! {
        <g
            row
            w="fit"
            h={48.0}
            rounded=999
            fill={0x0A0A0A}
            after_children={Stroke::new(1.0, Color::white_alpha(0.15))}
            underlay={Shadow::web_like(
                0.0,
                25.0,
                50.0,
                0.0,
                Color::rgba(0.0, 0.0, 0.0, 0.25),
            )}
            anchor="bottom"
            mb={12.0}
            is_overlay=true
            z=100
            align_v="center"
            gap={10.0}
        >
            <g
                row
                w={280.0}
                h={36.0}
                rounded=999
                after_children={Stroke::new(1.0, Color::white_alpha(0.15))}
                align_v="center"
                mx=6
            >
                <g ml={10.0}><text s={13.0} color={Color::WHITE}>
                    "The King asks the Queen to Risk a foxy Gift."
                </text></g>
                <g w="fill" />
                <g mr={10.0}><text s={11.0} color={0x9B9B9B}>"Reset"</text></g>
            </g>
            <g
                row
                w={180.0}
                h={36.0}
                rounded=999
                fill={Color::white_alpha(0.10)}
                align_v="center"
                gap={8.0}
            >
                <g ml={8.0}><text s={10.0} weight={700u16} color={0x999999}>"W"</text></g>
                <g w="fill" h={6.0} rounded={3.0} fill={Color::white_alpha(0.20)} />
                <g mr={8.0}><text s={11.0} color={Color::WHITE}>"400"</text></g>
            </g>
            {hud_stepper("A/A", "1.2")}
            {hud_stepper("VA", "0px")}
            <g w={1.0} h={16.0} fill={Color::white_alpha(0.15)} />
            <g row align_v="center" gap={4.0}>
                {hud_button("I")}
                {hud_button("AA")}
                {hud_button("U")}
            </g>
        </g>
    }
    .into_element()
}

fn hud_stepper(label: &'static str, val: &'static str) -> Element {
    view! {
        <g
            row
            h={36.0}
            rounded=999
            fill={Color::white_alpha(0.10)}
            align_v="center"
            gap={4.0}
            mx={8.0}
        >
            <text s={10.0} weight={700u16} color={0x999999}>{label}</text>
            <text s={12.0} color={Color::WHITE}>"-"</text>
            <text s={11.0} color={Color::WHITE}>{val}</text>
            <text s={12.0} color={Color::WHITE}>"+"</text>
        </g>
    }
    .into_element()
}

fn hud_button(label: &'static str) -> Element {
    view! {
        <g w={28.0} h={28.0} rounded=999 align_v="center" align_h="center">
            <text s={12.0} color={Color::white_alpha(0.70)}>{label}</text>
        </g>
    }
    .into_element()
}
