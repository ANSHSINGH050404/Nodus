# Nodus

Nodus is a local-first Markdown knowledge application. This glossary defines the
language the product and the code use. It is deliberately small.

## Language

**Workspace**:
A folder on disk that Nodus has opened. It contains Markdown notes and folders,
and nothing else that Nodus requires.
_Avoid_: Vault, project, library

**Note**:
A Markdown file inside a workspace. Its identity is its workspace-relative path.
_Avoid_: Document, file, page

**Folder**:
A directory inside a workspace. Folders organize notes but carry no meaning of
their own.
_Avoid_: Directory, group

**Entry**:
Any item shown in the file explorer: a folder, a note, an image, or another
file. Only notes are editable in Nodus.
_Avoid_: Item, node

**Source mode**:
The editor mode that shows and edits the Markdown source with syntax
highlighting.
_Avoid_: Edit mode, raw mode

**Live Preview**:
The writing mode that renders Markdown formatting in place while keeping the
underlying note as editable Markdown.
_Avoid_: WYSIWYG, preview mode

**Reading mode**:
The read-only mode that renders the note for reading, with clickable links and
checkboxes.
_Avoid_: Preview, render mode

**Theme**:
A named set of colors shared by the Nodus interface and notes. Each OpenCode
theme has a light and a dark variant.
_Avoid_: Skin, color scheme

**Classic theme**:
One of the seven original Nodus themes, each with a fixed light or dark
appearance. A Classic theme keeps its own colors even when a newer theme
has the same name.
_Avoid_: Legacy mode

**Color scheme**:
The choice of which theme variant to display. System follows the operating
system, while Light and Dark keep the chosen variant.
_Avoid_: Theme, editor mode

**Tab**:
A currently open note in the main area. A note has at most one tab.
_Avoid_: Buffer, document

**WikiLink**:
A reference written as `[[Target]]`, optionally with an alias (`[[Target|Label]]`)
or a heading (`[[Target#Heading]]`). A WikiLink points at a note by name, not by
URL.
_Avoid_: Internal link, double-bracket link

**Backlink**:
A WikiLink in another note that resolves to the current note.
_Avoid_: Incoming link, reference

**Outgoing link**:
A WikiLink in the current note that resolves to another note.
_Avoid_: Forward link

**Unresolved link**:
A WikiLink whose target does not match any note in the workspace.
_Avoid_: Broken link, missing link

**Ambiguous link**:
A WikiLink whose target matches more than one note. Nodus asks which note was
meant instead of guessing.
_Avoid_: Duplicate link

**Link index**:
The in-memory map of every note's outgoing links and every note's backlinks.
_Avoid_: Graph database, cache

**Graph**:
The network of notes connected by resolved WikiLinks. The **local graph** shows
one note and its neighbors; the **global graph** shows the whole workspace.
_Avoid_: Map, network view

**Living graph**:
The graph's presentation while motion is on: notes drift within a bounded radius
around the deterministic layout, links curve, and tracing a note warms it and its
neighbors. Motion is presentation only; the layout is unchanged, and the same
workspace drifts the same way in every session.
_Avoid_: Animation, physics simulation

**Trace**:
A visual highlight of a note and its immediate neighbors in the graph.
_Avoid_: Hover, focus

**Graph sound**:
Synthesized, user-initiated audio feedback for graph interactions (trace, open, toggle).
_Avoid_: Background music, ambient sound, UI sound

**Session**:
The set of open tabs, the active tab, and each note's view mode for one
workspace. A session is restored the next time the workspace opens.
_Avoid_: Layout, state

**Autosave**:
Writing a changed note to disk after a short pause, without a Save command.
_Avoid_: Sync

**Conflict**:
The state where a note changed on disk while its tab also has unsaved edits.
Nodus never resolves a conflict silently.
_Avoid_: Merge, overwrite

**Recovery draft**:
A durable copy of unsaved note changes that can be recovered after Nodus closes unexpectedly.
_Avoid_: Autosave, history version

**Trash entry**:
A deleted workspace entry retained for recovery until the user explicitly removes its retained copy.
_Avoid_: History version, draft

**Unlinked mention**:
An occurrence of a note title in another note that is not already a link and can be converted into a WikiLink after choosing its destination.
_Avoid_: Backlink, unresolved link

**Daily note**:
A note associated with one local calendar date, created in the configured daily-note folder using the daily template.
_Avoid_: Journal entry, diary file

**Bookmark**:
A workspace-specific shortcut to a note, folder, or saved search query.
_Avoid_: Favorite, pin

**Workspace backup**:
A separate copy of workspace notes and attachments with an inventory used to verify and restore its contents.
_Avoid_: Sync, recovery draft

**Rename preview**:
The proposed note path and incoming WikiLink changes shown before a rename or note move is applied.
_Avoid_: Automatic rename
