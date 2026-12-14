# The default theme is the branded Nodus theme

New profiles previously started on **OpenCode Dark** (`rune:oc-2`), whose blue
accent is OpenCode's identity rather than Nodus's. Recolouring imported themes
would break the promise that their source colours are exact, and Classic themes
keep their original fixed palettes (ADR 0005).

Add a first-class Rune entry, `rune:nodus`, with light and dark token overrides:
warm neutral surfaces and a Champagne Gold `#D4B483` accent in dark, with a
Bronze `#7A5A2E` accent for contrast in light. Make it the default for new
profiles. Imported Rune themes keep their exact colours, and Classic Nodus keeps
its historical amber palette.

## Consequences

- New profiles get a distinct Nodus identity without touching the 47 imported
  Rune palettes or the seven Classic palettes.
- The theme catalog and its tests change; brand pairs are checked against WCAG
  AA contrast.
- A future brand change updates one theme entry and the design documents, not
  every palette.
- Rune Nodus and Classic Nodus share a display name but are distinguished by
  collection and stable identifier, as ADR 0005 requires.
- A saved theme is never migrated. Profiles that already named OpenCode Dark or
  any other catalog theme keep it; new profiles and profiles whose saved theme is
  missing or unknown resolve to the branded default.
