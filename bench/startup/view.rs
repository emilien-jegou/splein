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
        "lorem_many" => (48, 16.0),
        _ => (0, 16.0),
    };
    let content = (0..paragraphs).map(|_| LOREM.repeat(8)).collect::<Vec<_>>();

    let children = content
        .into_iter()
        .map(|paragraph| {
            view! {
                <text size={size} line_height={size * 1.5} color={Color::BLACK}>
                    {paragraph}
                </text>
            }
            .into_element()
        })
        .collect::<Vec<_>>();
    view! {
        <g col w="fill" h="fill" gap={12.0} padding={24.0}>
            {children}
        </g>
    }
}
