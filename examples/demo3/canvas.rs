// Responsibility: Center canvas hosting search bar, responsive font grid, and dock.

use super::hud::render_floating_hud;
use super::icons::AppIcons;
use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::paint::Shadow;
use riode::prelude::*;

pub fn render_canvas(icons: &AppIcons) -> Element {
    view! {
        <g w="fill" h="fill" fill=Color::WHITE>
            <col w="fill" h="fill">
                {render_toolbar(icons)}
                <g w="fill" h=1.0 fill=Color::hex_alpha(0x08090C, 0.06) />
                <col w="fill" h="fill" m=16 gap=16>
                    {card_row(icons, "Inter", "Aa")}
                    {card_row(icons, "Inter", "Aa")}
                    {card_row(icons, "Arial (6)", "Aa")}
                    <row w="fill" h=80.0 items="center" justify="center" >
                        "All 2 font families loaded"
                    </row>
                </col>
            </col>
            {render_floating_hud()}
        </g>
    }
    .into_element()
}

fn render_toolbar(icons: &AppIcons) -> Element {
    view! {
        <row w="fill" h=52.0 items="center" gap=12.0 mx=16>
            <row
                w=344.0
                h=32.0
                rounded=999
                fill=Color::hex_alpha(0x999999, 0.12)
                items="center"
                gap=10.0
            >
                <g ml=10><img src=icons.search.clone() w=16 h=16  /></g>
                <text fs=14.0 color=0x7B7B7B>"Search font, family, tag..."</text>
            </row>
            <row
                h=32.0
                rounded=999
                stroke=(1.0, Color::hex_alpha(0x000000, 0.1))
                items="center"
                justify="center"
                gap=6.0
            >
                <g ml=14><img src=icons.filter.clone() w=16 h=16  /></g>
                <g mr=14 >"Filters"</g>
            </row>
            <row w="fill" h=32.0 items="center" gap=12.0>
                <g w="fill" h=6.0 rounded=3.0 fill=Color::hex_alpha(0x000000, 0.07)>
                    <g w=Size::percent(0.40) h="fill" rounded=3.0 fill=0x1019EC />
                </g>
                <text fs=14.0 color=0x2B2B2B>"24px"</text>
            </row>
            <row
                h=32.0
                rounded=999
                fill=Color::hex_alpha(0x08090C, 0.04)
                items="center"
            >
                <row
                    h=28.0
                    rounded=999
                    fill=Color::WHITE
                    shadow=Shadow::web_like().offset_x(0.0).offset_y(1.0).blur(3.0).spread(0.0).color(Color::hex_alpha(0x000000, 0.1)).call()
                    items="center"
                    justify="center"
                 >
                    "Grid"
                </row>
                <row h=28.0 rounded=999 items="center" justify="center" >
                    "List"
                </row>
            </row>
        </row>
    }
    .into_element()
}

fn card_row(icons: &AppIcons, name: &'static str, sample: &'static str) -> Element {
    view! {
        <row w="fill" gap=12.0>
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
            {font_card(icons, name, sample)}
        </row>
    }
    .into_element()
}

fn font_card(icons: &AppIcons, name: &'static str, sample: &'static str) -> Element {
    view! {
        <col
            w="fill"
            h=220.0
            rounded=16.0
            fill=Color::WHITE
            stroke=(1.0, Color::hex_alpha(0x08090C, 0.06))
        >
            <row w="fill" items="center" m=8.0>
                <g w=6.0 h=6.0 rounded=999 fill=0x999999 />
                <g ml=4.0 >"V"</g>
                <g ml=4.0 >{name}</g>
                <g w="fill" />
                <img src=icons.star.clone() w=15 h=15 />
            </row>
            <col w="fill" h="fill" items="center" justify="center" >
                {sample}
            </col>
        </col>
    }
    .into_element()
}
