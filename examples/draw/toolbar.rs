// Responsibility: The titlebar — traffic lights, the board's name, the centred tool pill and share.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::icons::*;

/// The four marks in the centre pill, in order.
pub const TOOLS: [Icon; 4] = [Icon::Text, Icon::Shapes, Icon::Library, Icon::Pen];

/// Which tool the pill has held. `1` is the shape tool, which is the one that opens the picker.
pub const SHAPE_TOOL: usize = 1;

/// One traffic light.
#[component]
fn Light(tint: u32) -> impl IntoElement {
    view! {
        <g w=12.0 h=12.0 rounded=999.0 fill=Color::hex(tint) stroke=(0.5, Color::hex_alpha(0x000000, 0.06)) />
    }
}

/// The centred tool pill.
#[component]
fn ToolPill(tool: Signal<usize>, picker: Signal<bool>) -> impl IntoElement {
    let buttons = TOOLS
        .iter()
        .enumerate()
        .map(|(index, icon)| {
            let icon = *icon;
            let held = tool.map(move |now| now == index);
            let press: Rc<dyn Fn()> = Rc::new(move || {
                tool.set(index);
                if index == SHAPE_TOOL {
                    picker.set(!picker.get());
                }
            });
            view! {
                <IconButton icon=icon size=28.0 tint=BODY active=held on-press=press />
            }
        })
        .collect::<Vec<_>>();
    view! {
        <Pill>{buttons}</Pill>
    }
}

/// The titlebar.
///
/// It is a row in the window's flow, with the tool pill laid over its middle: the pill is centred on
/// the *window* rather than on whatever space the sides leave, so it does not drift when the sidebar
/// opens or the share buttons change width.
#[component]
pub fn Titlebar(
    tool: Signal<usize>,
    picker: Signal<bool>,
    sidebar: Signal<bool>,
) -> impl IntoElement {
    let toggle_sidebar = {
        let sidebar = sidebar;
        Rc::new(move || sidebar.set(!sidebar.get())) as Rc<dyn Fn()>
    };
    view! {
        <g w="fill" h=BAR_HEIGHT>
            <row absolute left=0.0 top=0.0 w="fill" h=BAR_HEIGHT items="center" px=18.0 gap=10.0>
                <row gap=8.0>
                    <Light tint=0xFF5F57 />
                    <Light tint=0xFEBC2E />
                    <Light tint=0x28C840 />
                </row>
                <g w=10.0 />
                <IconButton
                    icon=Icon::Sidebar
                    size=26.0
                    tint=BODY
                    active={sidebar.map(|open| open)}
                    on-press=toggle_sidebar
                />
                <col
                    w=30.0
                    h=30.0
                    rounded=999.0
                    fill=Color::white_alpha(1.0)
                    stroke=(1.0, hairline())
                    place="center"
                    cursor="pointer"
                >
                    <Glyph icon=Icon::Back size=13.0 tint=BODY weight=1.9 />
                </col>
                <text fs=15.5 fw=600 color=INK>{"MacHow2 Flowchart"}</text>
                <g w="fill" />
                <IconButton icon=Icon::Share size=26.0 tint=BODY on-press={Rc::new(|| {}) as Rc<dyn Fn()>} />
                <IconButton icon=Icon::Edit size=26.0 tint=BODY on-press={Rc::new(|| {}) as Rc<dyn Fn()>} />
            </row>
            <row absolute left=0.0 top=9.0 w="fill" place="center" hit-test="passthrough">
                <ToolPill tool=tool picker=picker />
            </row>
        </g>
    }
}
