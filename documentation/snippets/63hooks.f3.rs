// 63Hooks.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    let user_id = use_signal(1_u32);
    // the read of `user_id` is what restarts this work when it changes
    let user = use_resource(move || async move {
        let label = format!("user {}", user_id());
        std::future::ready(Ok::<String, String>(label)).await
    });

    let text = match user.get() {
        Resource::Pending => String::from("loading"),
        Resource::Ready(name) => name,
        Resource::Failed(error) => format!("failed: {error}"),
        Resource::Broken(why) => format!("broken: {why}"),
    };
    };
}
