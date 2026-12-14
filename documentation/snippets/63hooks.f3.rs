// 63Hooks.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let user_id = use_signal(1_u32);
    // the read of `user_id` is what restarts this work when it changes
    let user = use_resource(move || async move {
        let label = format!("user {}", user_id());
        std::future::ready(Ok::<String, String>(label)).await
    });

    // not `let text = match user.get() …`: a value computed in the body is a value
    // computed once, at mount. The branch has to be a flow node to be live.
    view! {
        <col gap=4>
            match user.get() {
                Resource::Pending => { "loading" }
                Resource::Ready(name) => { {name.clone()} }
                Resource::Failed(error) => { {format!("failed: {error}")} }
                Resource::Broken(why) => { {format!("broken: {why}")} }
            }
        </col>
    }
}
