use riode::prelude::*;

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. \
    Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ";

#[component(name = "startup_bench::Page")]
pub fn Page() -> impl IntoElement {
    let page = std::env::var("RIODE_BENCH_SCENARIO")
        .unwrap_or_default()
        .rsplit('.')
        .next()
        .unwrap_or("white")
        .to_owned();
    let (paragraphs, size) = match page.as_str() {
        "lorem_16" => (8, 16.0),
        "lorem_32" => (8, 32.0),
        "lorem_mixed" => (12, 16.0),
        "lorem_many" => (48, 16.0),
        _ => (0, 16.0),
    };
    let content = (0..paragraphs).map(|index| (index, LOREM.repeat(8)));

    // `view!` needs a concrete child list, not a lazy iterator.
    #[allow(clippy::needless_collect)]
    let children = content
        .into_iter()
        .map(|(index, paragraph)| {
            let font_size = if page == "lorem_mixed" {
                [12.0, 16.0, 24.0, 32.0][index % 4]
            } else {
                size
            };
            view! {
                <text fs={font_size} lh={font_size * 1.5} color={Color::BLACK}>
                    {paragraph}
                </text>
            }
            .into_element()
        })
        .collect::<Vec<_>>();
    view! {
        <col w="fill" h="fill" gap={12.0} p={24.0}>
            {children}
        </col>
    }
}
