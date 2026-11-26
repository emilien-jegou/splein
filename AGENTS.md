read '.agents/' folder, you need to follow the coding-styles.md guidelines

Never take screenshots and never perform visual confirmation of the UI. The user is in charge of visual verification.

Before finishing any coding task, run `cargo lint` and require exit 0. It is the blocking gate for module boundaries, responsibility headers, the 250 code-line budget, and Clippy warning regressions. Read `.agents/skills/riode-lint.md`.
