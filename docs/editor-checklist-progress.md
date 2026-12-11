# Editor checklist progress

Source: [Design Editor checks in R&D](https://www.figma.com/design/qhtun68DWp5JGsVjRizJU8/R-D?node-id=644-24828), reviewed December 5, 2026.

This is a local implementation tracker. It does not change approval statuses in Figma.

## Implemented locally, awaiting user verification
- Top tabs: inline rename, context actions, blue groups, new-file tab with search and recents, Drafts, and reopen closed tab.
- Project, folder, and file search.
- Main menu / Edit: add Cut and Deselect all; allow external clipboard Paste without an internal copy; disable modifying commands for read-only documents; platform shortcut labels; shared 13-point menu text and 28-point rows.

- View: separate sidebar and full editor UI toggles; full-width canvas with a visible restore control; 50%, 100%, and 200% zoom presets. Panel preferences survive focus mode.

## Main menu implementation pass completed locally
- Object: masks, visibility, locking, component variants, main-component navigation, and instance reset are available alongside grouping and stacking.
- Text: strikethrough and existing formatting commands; multi-layer formatting uses a single undo step.
- Arrange: alignment, horizontal/vertical distribution, flips, and quarter-turn rotations. Advertised alignment shortcuts are now handled.
- Widgets: built-in sticky notes, tables, code blocks, shapes, connectors, and stamps in board files. Design files offer a New board entry.
- Preferences: hover highlighting and pixel snapping, saved per library; existing rendering, update, language, AI, and agent settings retained.
- Libraries: opens the existing library manager instead of a disabled placeholder.
- Plugins and Help retain their existing working managers/dialogs. Network-dependent plugin and agent integration tests require a normal host environment.
- Document-modifying menu actions are disabled for read-only files and the shared dispatcher also rejects direct mutation requests.
- Place Image uses Cmd/Ctrl+Shift+I, avoiding the Combine Variants shortcut.

These are A11y-supported menu actions, not a claim of Figma marketplace/runtime compatibility. User visual acceptance and native cross-platform checks remain outstanding.

## Outstanding native verification
The macOS tab drag guard still needs user confirmation on the real app; simulated tests cannot establish Cocoa window dragging behavior.

## File commands (December 6, 2026)
- File-name dropdown now contains file actions, rather than selection/grouping commands.
- Rename activates the current top-tab editor; Duplicate saves current edits then opens an independent copy; Move saves before opening the existing project/folder picker.
- Version history, named versions, local copy, PNG export, library management/publishing and Share are directly accessible.
- Rename/Duplicate/Move are limited to local writable library files outside active collaboration sessions.
- Branching and file color-profile conversion are not implemented by this pass; they require document/storage/rendering work beyond menu wiring.

## Pages (December 6, 2026)
- Search button opens a case-insensitive page-name filter with an empty state; filtering does not change the active page.
- Page menu adds Move up / Move down with boundary states and undo, alongside Rename, Duplicate and Delete.
- Dragging outside the page list cancels reorder; dragging while filtering is disabled to avoid ambiguous insertion positions.
- Read-only page operations are blocked before allocating IDs or changing active page; last-page deletion remains protected.
- Empty rename values are ignored, new page names are unique, and adding a page clears the search query.
- Copy-link-to-page remains pending: local file URLs currently identify a file only.

### Pages and Layers layout
- Page rows now match layer row height and square hover/selection corners.
- Click Pages or Layers headers to collapse/expand their lists; collapsing Pages gives Layers more space. Search/add controls expand their section independently.
- Developer-mode navigation remains available independently of the normal Layers collapse state.
