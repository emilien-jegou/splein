// Responsibility: The titlebar — the rail toggle, the board's name, the centred tool pill and share.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::icons::*;

/// The four marks in the centre pill, in order.
pub const TOOLS: [Icon; 4] = [Icon::Text, Icon::Shapes, Icon::Library, Icon::Pen];

/// Which tool the pill has held. The shape tool is the one that opens the picker.
pub const SHAPE_TOOL: usize = 1;

/// The centred tool pill.
///
/// The held mark is the pill's own `Signal<usize>` read per button: a button is told which index to
/// look for, rather than owning a boolean it keeps in step with its neighbours.
#[component]
fn ToolPill(tool: Signal<usize>, hover: Signal<usize>, picker: Signal<bool>) -> impl IntoElement {
    let buttons = TOOLS
        .iter()
        .enumerate()
        .map(|(index, icon)| {
            let press: Rc<dyn Fn()> = Rc::new(move || {
                tool.set(index);
                if index == SHAPE_TOOL {
                    picker.set(!picker.get());
                }
            });
            view! {
                <IconButton
                    icon=*icon
                    size=28.0
                    tint=BODY
                    mark=Mark::At(tool, index)
                    hover=Mark::At(hover, index)
                    on-press=press
                />
            }
        })
        .collect::<Vec<_>>();
    view! {
        <Pill>{buttons}</Pill>
    }
}

/// The titlebar.
///
/// A row in the window's flow, with the tool pill laid over its middle: the pill is centred on the
/// *window*, so it does not drift when the rail opens or the right-hand buttons change width.
#[component]
pub fn Titlebar(
    tool: Signal<usize>,
    tool_hover: Signal<usize>,
    picker: Signal<bool>,
    sidebar: Signal<bool>,
) -> impl IntoElement {
    let toggle = Rc::new(move || sidebar.set(!sidebar.get())) as Rc<dyn Fn()>;
    view! {
        <g w="fill" h=BAR_HEIGHT>
            <row absolute left=0.0 top=0.0 w="fill" h=BAR_HEIGHT items="center" px=14.0 gap=10.0>
                <IconButton
                    icon=Icon::Sidebar
                    size=28.0
                    tint=BODY
                    mark=Mark::On(sidebar)
                    on-press=toggle
                />
                <row
                    w=30.0
                    h=30.0
                    rounded=999.0
                    fill=Color::white_alpha(1.0)
                    stroke=(1.0, hairline())
                    place="center"
                    cursor="pointer"
                    role="button"
                    label={Icon::Back.name()}
                >
                    <Glyph icon=Icon::Back size=14.0 tint=BODY weight=1.8 />
                </row>
                <text fs=15.5 fw=600 color=INK>{"MacHow2 Flowchart"}</text>
                <g w="fill" />
                <IconButton
                    icon=Icon::Share
                    size=28.0
                    tint=BODY
                    on-press={Rc::new(|| {}) as Rc<dyn Fn()>}
                />
                <IconButton
                    icon=Icon::Edit
                    size=28.0
                    tint=BODY
                    on-press={Rc::new(|| {}) as Rc<dyn Fn()>}
                />
            </row>
            <row absolute left=0.0 top=9.0 w="fill" place="center" hit-test="passthrough">
                <ToolPill tool=tool hover=tool_hover picker=picker />
            </row>
        </g>
    }
}
