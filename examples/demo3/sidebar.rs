// Responsibility: Left navigation sidebar with category pills and local storage progress.

use super::icons::AppIcons;
use riode::prelude::*;
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::props::{fill, rounded};

pub fn render_sidebar(icons: &AppIcons) -> Element {
    view! {
        <g row w={261.0} h="fill">
            <g col w={260.0} h="fill" m=12>
                <g col w="fill" gap=24>
                    <g row w="fill" align_v="center" gap=10 mx=4>
                        <img src={icons.logo.clone()} w=24 h=24 />
                        <text s=18 weight=700 color={0x0A0A0A}>"Optype"</text>
                    </g>
                    <g col w="fill" gap=2>
                        {nav_item(icons, "All Fonts", "8", true)}
                        {nav_item_with_status("Active Fonts", "0", 0x009530)}
                        {nav_item_with_star(icons, "Favorites", "18")}
                    </g>
                    <g col w="fill" gap=2>
                        <g ml=4><text s=12 color={0x999999}>"Folders"</text></g>
                        {folder_item(icons, "MySans", "18")}
                        {folder_item(icons, "MySerif", "8")}
                    </g>
                </g>
                <g h="fill" />
                {storage_card(icons)}
            </g>
            <g w=1 h="fill" fill={Color::hex_alpha(0x08090C, 0.06)} />
        </g>
    }
    .into_element()
}

fn icon_slot(child: Element) -> Element {
    view! {
        <g w=18 h=18 align_v="center" align_h="center" ml=6>{child}</g>
    }
    .into_element()
}

fn nav_item(
    icons: &AppIcons,
    label: &'static str,
    count: &'static str,
    active: bool,
) -> Element {
    view! {
        <g
            row
            w="fill"
            h=32
            rounded=10
            fill={if active {
                Color::hex_alpha(0x08090C, 0.06)
            } else {
                Color::TRANSPARENT
            }}
            align_v="center"
            mx=4
        >
            {icon_slot(view! { <img src={icons.storage.clone()} w=16 h=16 /> }.into_element())}
            <text s=14 weight={if active { 500u16 } else { 400u16 }} color={0x0A0A0A}>
                {label}
            </text>
            <g w="fill" />
            <g mr=10><text s=12 color={0x999999}>{count}</text></g>
        </g>
    }
    .into_element()
}

fn nav_item_with_status(
    label: &'static str,
    count: &'static str,
    dot: impl Into<Color>,
) -> Element {
    let dot = dot.into();
    view! {
        <g row w="fill" h=32 rounded=10 align_v="center" gap=10 mx=4>
            {icon_slot(
                view! {
                    <g
                        w=7
                        h=7
                        rounded=999
                        fill={dot}
                        underlay={Shadow::from("0 0 4 0 #D5FFD7")}
                    />
                }
                .into_element(),
            )}
            <text s=14 color={0x0A0A0A}>{label}</text>
            <g w="fill" />
            <g mr=10><text s=12 color={0x999999}>{count}</text></g>
        </g>
    }
    .into_element()
}

fn nav_item_with_star(
    icons: &AppIcons,
    label: &'static str,
    count: &'static str,
) -> Element {
    view! {
        <g row w="fill" h=32 rounded=10 align_v="center" gap=10 mx=4>
            {icon_slot(view! { <img src={icons.star.clone()} w=15 h=15 /> }.into_element())}
            <text s=14 color={0x0A0A0A}>{label}</text>
            <g w="fill" />
            <g mr=10><text s=12 color={0x999999}>{count}</text></g>
        </g>
    }
    .into_element()
}

fn folder_item(icons: &AppIcons, name: &'static str, count: &'static str) -> Element {
    view! {
        <g row w="fill" h=32 rounded=10 align_v="center" gap=10 mx=4>
            {icon_slot(view! { <img src={icons.folder.clone()} w=18 h=18 /> }.into_element())}
            <text s=14 color={0x0A0A0A}>{name}</text>
            <g w="fill" />
            <g mr=10><text s=12 color={0x999999}>{count}</text></g>
        </g>
    }
    .into_element()
}

fn storage_card(icons: &AppIcons) -> Element {
    view! {
        <g col w="fill" gap=8 m=12>
            <g row align_v="center" gap=6>
                <img src={icons.storage.clone()} w=15 h=15 />
                <text s=13 weight=500 color={Color::BLACK}>"Local Storage"</text>
            </g>
            <g w="fill" h=6 rounded=999 fill={Color::hex_alpha(0x08090C, 0.06)}>
                <g w={Size::percent(0.70)} h="fill" rounded=999 fill={0x4F4F4F} />
            </g>
            <g row w="fill" align_v="center">
                <text s=10 color={0x737373}>"15MB used of 2048MB"</text>
                <g w="fill" />
                <text s=10 weight=500 color={0x1019EC}>"Clear"</text>
            </g>
        </g>
    }
    .into_element()
}
