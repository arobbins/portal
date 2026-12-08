---
paths:
  - "assets/js/theme.js"
  - "assets/css/variables.css"
  - "src/theme.rs"
  - "src/components/theme_switcher.rs"
  - "e2e/tests/theme.spec.ts"
---

# Theming

`color-scheme` on `<html>` picks the `light-dark()` side. `data-theme` is
`light`, `dark` (default) or `system` (follows the OS). The server reads the
`theme` cookie in `inject_globals` (`src/theme.rs`) and renders `data-theme`
and `<meta name="color-scheme">`, so there's no flash of the wrong theme.
All theme JS lives in `assets/js/theme.js` (loaded in `<head>`):
`theme_switcher` calls `window.setTheme`, and every page load or
back/forward restore re-applies the cookie's theme, because browsers can
show a cached copy rendered before the switch. Without JS the switcher falls
back to `POST /theme`.
