// Responsibility: Scenario-specific minimal benchmark surfaces.

use super::rows::*;
use riode::prelude::*;

#[component(name = "scroll_bench::Page")]
pub fn Page() -> impl IntoElement {
    let scrollview_mode = is_scrollview_scale();
    let virtual_scroll_mode = is_virtual_scroll();
    let scrollview_rows = scrollview_row_count();
    let virtual_rows = virtual_row_count();

    let scrollview = use_scroll(0.0);
    let scrollview_direction = use_signal(1.0f32);
    if scrollview_mode {
        let scrollview = scrollview.clone();
        let direction = scrollview_direction;
        use_interval(1.0 / AUTO_SCROLL_HZ as f32, move || {
            let (offset, max) = (scrollview.offset().get(), scrollview.max().get());
            if offset >= max {
                direction.set(-1.0);
            } else if offset <= 0.0 {
                direction.set(1.0);
            }
            scrollview.scroll_by(direction.get() * AUTO_SCROLL_STEP_PX);
        });
    }

    let virtual_list = use_scroll(0.0);
    if virtual_scroll_mode {
        let virtual_list = virtual_list.clone();
        use_interval(1.0 / AUTO_SCROLL_HZ as f32, move || {
            let (offset, max) = (virtual_list.offset().get(), virtual_list.max().get());
            let next = if offset >= max {
                0.0
            } else {
                (offset + AUTO_SCROLL_STEP_PX).min(max)
            };
            virtual_list.scroll_to(next);
        });
    }

    let workload = if scrollview_mode {
        view! {
            <LinearScrollWorkload handle={scrollview} row_count={scrollview_rows} />
        }
        .into_element()
    } else {
        view! {
            <VirtualListWorkload handle={virtual_list} row_count={virtual_rows} />
        }
        .into_element()
    };

    view! {
        <col w="fill" h="fill">
            {workload}
        </col>
    }
}
