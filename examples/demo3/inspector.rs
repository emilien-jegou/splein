// Responsibility: Right details inspector displaying metrics and variable font sliders.

use super::icons::AppIcons;
use riode::prelude::*;
use riode::scene::ImageSource;
use riode_primitives::props::{fill, rounded};

pub fn render_inspector(icons: &AppIcons) -> Element {
    view! {
        <g row w={361.0} h="fill">
            <g w={1.0} h="fill" fill={Color::hex_alpha(0x08090C, 0.06)} />
            <g col w={360.0} h="fill" fill={0xFCFCFC}>
                <g row w="fill" align_v="center" mx=16 mt=16>
                    <text s={16.0} weight={500u16} color={0x0A0A0A}>"Universal Sans"</text>
                    <g w="fill" />
                    <g row h={24.0} rounded={6.0} fill={0xE9FFEB} align_v="center" gap={6.0}>
                        <g
                            w={6.0}
                            h={6.0}
                            rounded=999
                            fill={0x008E2D}
                            ml={8.0}
                        />
                        <g mr={8.0}><text s={12.0} weight={500u16} color={0x025719}>"Active"</text></g>
                    </g>
                </g>
                <g row w="fill" h={32.0} mt={8.0}>
                    {tab("General", true)}
                    {tab("Variants", false)}
                    {tab("Instances", false)}
                    {tab("Alternatives", false)}
                </g>
                <g w="fill" h={1.0} fill={Color::hex_alpha(0x08090C, 0.06)} />
                <g col w="fill" mx=16 mt=16 gap={14.0}>
                    <text s={13.0} weight={500u16} color={Color::BLACK}>"Details"</text>
                    {key_value("Font name", "UniversalSans-Regular", None)}
                    {key_value("Designer", "Jhon Batista", Some(&icons.link))}
                    {key_value("Publisher", "BatistaCorp", Some(&icons.link))}
                </g>
                <g
                    w="fill"
                    h={1.0}
                    fill={Color::hex_alpha(0x08090C, 0.06)}
                    my={16.0}
                />
                <g col w="fill" mx=16 gap={10.0}>
                    <text s={13.0} weight={500u16} color={Color::BLACK}>"Metrics"</text>
                    <g row w="fill" gap={8.0}>
                        {metric_tile("Ascender", "910")}
                        {metric_tile("Cap Height", "690")}
                    </g>
                    <g row w="fill" gap={8.0}>
                        {metric_tile("x-Height", "540")}
                        {metric_tile("Descender", "-210")}
                    </g>
                </g>
                <g
                    w="fill"
                    h={1.0}
                    fill={Color::hex_alpha(0x08090C, 0.06)}
                    my={16.0}
                />
                <g col w="fill" mx=16 gap={12.0}>
                    <g row w="fill">
                        <text s={13.0} weight={500u16} color={Color::BLACK}>"Axes"</text>
                        <g w="fill" />
                        <text s={10.0} color={0x525252}>"Reset"</text>
                    </g>
                    {axis_slider("Weight (wght)", "400")}
                    {axis_slider("Width (wdth)", "100%")}
                    {axis_slider("Optical Size (opsz)", "50pt")}
                </g>
            </g>
        </g>
    }
    .into_element()
}

fn tab(label: &'static str, active: bool) -> Element {
    view! {
        <g w="fill" h="fill" align_v="center" align_h="center">
            <text
                s={13.0}
                weight={if active { 500u16 } else { 400u16 }}
                color={if active {
                    Color::BLACK
                } else {
                    Color::hex(0x888888)
                }}
            >{label}</text>
        </g>
    }
    .into_element()
}

fn key_value(key: &'static str, val: &'static str, icon: Option<&ImageSource>) -> Element {
    view! {
        <g row w="fill" align_v="center">
            <g w={74.0}>
                <text s={13.0} color={Color::BLACK}>{key}</text>
            </g>
            <text s={13.0} color={0x888888}>{val}</text>
            <g w="fill" />
            {if let Some(icon) = icon {
                view! { <img src={icon.clone()} w=10 h=10 /> }.into_element()
            } else {
                view! { <g /> }.into_element()
            }}
        </g>
    }
    .into_element()
}

fn metric_tile(label: &'static str, val: &'static str) -> Element {
    view! {
        <g
            row
            w="fill"
            h={32.0}
            rounded={8.0}
            fill={Color::hex_alpha(0x08090C, 0.03)}
            align_v="center"
            mx={8.0}
        >
            <text s={12.0} color={0x525252}>{label}</text>
            <g w="fill" />
            <text s={12.0} weight={500u16} color={0x0A0A0A}>{val}</text>
        </g>
    }
    .into_element()
}

fn axis_slider(label: &'static str, val: &'static str) -> Element {
    view! {
        <g col w="fill" gap={6.0}>
            <g row w="fill">
                <text s={11.0} color={0x525252}>{label}</text>
                <g w="fill" />
                <text s={11.0} weight={700u16} color={0x0A0A0A}>{val}</text>
            </g>
            <g w="fill" h={6.0} rounded={3.0} fill={Color::hex_alpha(0x08090C, 0.04)}>
                <g w={Size::percent(0.50)} h="fill" rounded={3.0} fill={0x1019EC} />
            </g>
        </g>
    }
    .into_element()
}
