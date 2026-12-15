use riode::paint::props::{fill, rounded};
use riode::prelude::*;

#[component]
pub fn Page() -> GroupElement {
    view! {
        <col gap=14 justify="center" px=16 pt=20 pb=16 w=260 rounded=10.0 fill=0xFFFFFF clip>
            <col gap=10 px=6 pb=2 w="fill">
                <text fs=13 fw=700 color="#000000D9" font-family="SF Pro" lh=16 w="fill">"Save this message as a draft?"</text>
                <text fs=11 color="#000000D9" font-family="SF Pro" lh=14 w="fill">"This message has not been sent and contains unsaved changes. You can save it as a draft to work on later."</text>
            </col>
            <col gap=6 w=228>
                <row place="center" px=8 w="fill" h=28 rounded=100.0 fill=0x0088FF clip >
                    "Save"
                </row>
                <row place="center" px=8 w="fill" h=28 rounded=100.0 clip>
                    <g w=228 h=28 absolute rounded=100.0 fill=Color::rgba().r(243.0 / 255.0).g(243.0 / 255.0).b(243.0 / 255.0).a(0.23).call() />
                    <text fs=13 fw=500 color=0xF52F32 font-family="SF Pro" lh=16>"Delete\nme"</text>
                </row>
                <row place="center" px=8 w="fill" h=28 rounded=100.0 fill=0xE6E6E6 clip >
                    "Cancel"
                </row>
            </col>
        </col>
    }
}
