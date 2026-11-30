# Living graph: motion and opt-in sound

The Graph view adopts the marketing site's living-graph treatment: notes drift
around a deterministic base layout, the traced note and its neighbours warm in
the accent colour, links curve, and a faint dust layer sits behind local graphs.
The active note stays marked; hovering traces another note and returns to the
active note when the pointer leaves. There is no auto-tour. Clicking a node
opens the note and closes the graph, and a compact readout shows the traced
note's title, path and link count.

Motion is presentation, not data. The force layout remains the source of
positions, and the animation is a bounded drift plus eased heat. Local and small
graphs keep the full effect; global or large graphs drop dust and cursor
repulsion and cap the animation frame rate. The view stops animating when the
window is unfocused or hidden. The active theme supplies every colour, so the
graph does not become a fixed warm skin.

Sound is opt-in and off by default. When enabled from the graph header or the
command palette, tracing a note plays a stable pentatonic voice derived from
that note, panned by its horizontal position; opening a note plays a lower tone,
and toggling sound plays a short confirmation. The instrument is synthesized in
Rust rather than shipped as audio files, with a small polyphony limit and a rate
limit so fast pointer movement cannot machine-gun the mix. The preference is
global and stored in the user's config with the rest of the app state. The
keyboard traversal uses the same trace and sound path as the pointer.

The site's warm fixed palette, auto-tour, click-to-pin and illustrative copy
were rejected. They work on a marketing page but fight the real active note,
break non-default themes, and make the graph feel like a screensaver. Sample
playback and an ambient bed were rejected because they add assets and a second
audio design surface for little gain. A manual motion toggle is included because
GPUI does not expose a cross-platform reduced-motion flag; OS-level detection
can be added later without changing the setting.

## Consequences

- The app gains one audio dependency and an audio thread; audio failures are
  never allowed to affect graph interaction.
- The Graph view needs a frame loop, a trace state, and a readout; it becomes a
  real navigation surface rather than a static diagram.
- Large global graphs are deliberately calmer than local graphs. This is a
  performance choice as well as a visual one.
- Sound remains off until the user asks for it, and is remembered per user, not
  per workspace.
