# Design rules

## Interaction

- **React feature workflows with distinct responsibilities use focused hooks or components; composition hooks only wire those workflows together.**
  Why: reduce leaky abstractions, tight coupling, and clunky code.
  <!-- 2026-12-08: "Remove leaky abstraction, tight coupling of concepts (use hooks / divide components), code smells." -->

- **Navigation and URL-resolution effects must not rerun solely because parent callback identities change; keep event handlers out of effect dependencies when their identity is not part of the effect's state.**
  Why: callback identity changes can retrigger navigation work unnecessarily.
  <!-- 2026-12-08: "this is an horrible anti-pattern: }, [comments, onOpen, onUnresolved, pathname, pendingId, ready]);" -->
