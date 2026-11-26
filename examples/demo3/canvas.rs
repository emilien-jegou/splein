// Responsibility: Center canvas hosting search bar, responsive font grid, and dock.

use super::hud::render_floating_hud;
use super::icons::AppIcons;
use riode::dsl::CoreElement;
use riode::prelude::*;
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;

pub fn render_canvas(icons: &AppIcons) -> Element {
    view! {
        <g w="fill" h="fill" fill={Color::WHITE}>
            <g col w="fill" h="fill">
                {render_toolbar(icons)}
                <g w="fill" h={1.0} fill={Color::hex_alpha(0x08090C, 0.06)} />
                <g col w="fill" h="fill" m=16 gap=16>
                    {card_row(icons, "Inter", "Aa")}
                    {card_row(icons, "Inter", "Aa")}
                    {card_row(icons, "Arial (6)", "Aa")}
                    <g row w="fill" h={80.0} align_v="center" align_h="center">
                        <text s=12 color={0x999999}>"All 2 font families loaded"</text>
                    </g>
                </g>
            </g>
            {render_floating_hud()}
        </g>
    }
    .into_element()
}

fn render_toolbar(icons: &AppIcons) -> Element {
    view! {
        <g row w="fill" h={52.0} align_v="center" gap={12.0} mx=16>
            <g
                row
                w={344.0}
                h={32.0}
                rounded=999
                fill={Color::hex_alpha(0x999999, 0.12)}
                align_v="center"
                gap={10.0}
            >
                <g ml=10><img src={icons.search.clone()} w=16 h=16  /></g>
                <text s={14.0} color={0x7B7B7B}>"Search font, family, tag..."</text>
            </g>
            <g
                row
                h={32.0}
                rounded=999
                after_children={Stroke::new(1.0, Color::hex_alpha(0x000000, 0.1))}
                align_v="center"
                align_h="center"
                gap={6.0}
            >
                <g ml=14><img src={icons.filter.clone()} w=16 h=16  /></g>
                <g mr=14><text s={14.0} weight={500u16} color={0x0A0A0A}>"Filters"</text></g>
            </g>
            <g row w="fill" h={32.0} align_v="center" gap={12.0}>
                <g w="fill" h={6.0} rounded={3.0} fill={Color::hex_alpha(0x000000, 0.07)}>
                    <g w={Size::percent(0.40)} h="fill" rounded={3.0} fill={0x1019EC} />
                </g>
                <text s={14.0} color={0x2B2B2B}>"24px"</text>
            </g>
            <g
                row
                h={32.0}
                rounded=999
                fill={Color::hex_alpha(0x08090C, 0.04)}
                align_v="center"
            >
                <g
                    h={28.0}
                    rounded=999
                    fill={Color::WHITE}
                    underlay={Shadow::web_like(
                        0.0,
                        1.0,
                        3.0,
                        0.0,
                        Color::hex_alpha(0x000000, 0.1),
                    )}
                    align_v="center"
                    align_h="center"
                >
                    <text s={14.0} weight={500u16} color={0x0A0A0A} mx=12>"Grid"</text>
                </g>
                <g h={28.0} rounded=999 align_v="center" align_h="center">
                    <text s={12.0} color={0x525252} mx=12>"List"</text>
                </g>
            </g>
        </g>
    }
    .into_element()
}

fn card_row(icons: &AppIcons, name: &'static str, sample: &'static str) -> Element {
    view! {
        <g row w="fill" gap={12.0}>
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
        </g>
    }
    .into_element()
}

fn font_card(icons: &AppIcons, name: &'static str, sample: &'static str) -> Element {
    view! {
        <g
            col
            w="fill"
            h={220.0}
            rounded={16.0}
            fill={Color::WHITE}
            after_children={Stroke::new(1.0, Color::hex_alpha(0x08090C, 0.06))}
        >
            <g row w="fill" align_v="center" m={8.0}>
                <g w={6.0} h={6.0} rounded=999 fill={0x999999} />
                <g ml={4.0}><text s={13.0} weight={700u16} color={0x1019EC}>"V"</text></g>
                <g ml={4.0}><text s={13.0} weight={500u16} color={0x0A0A0A}>{name}</text></g>
                <g w="fill" />
                <img src={icons.star.clone()} w=15 h=15 />
            </g>
            <g col w="fill" h="fill" align_v="center" align_h="center">
                <text s={90.0} color={0x0A0A0A}>{sample}</text>
            </g>
        </g>
    }
    .into_element()
}
