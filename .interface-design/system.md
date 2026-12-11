# A11y interface rules

Use the interface-design skill for every new UI design or change. The user requested this as a standing preference. Apply these established rules without asking for design approval again for routine UI work.

## Intent and visual language
A professional design editor: compact, readable controls that keep attention on the canvas. Reuse A11y's charcoal surfaces, light primary labels, muted secondary text, subtle borders, and blue selection/focus accents. Use existing theme tokens and font families.

## Menus
- App-rendered menus use the existing proportional editor typeface at 13 logical points.
- Full-width interactive rows are at least 28 logical points high.
- Panel padding: 8 points; row horizontal padding: 8 points (16 total from panel edge).
- Base spacing unit: 4 points; separate distinct action groups with a subtle divider and 4-point spacing.
- Use theme menu corner radius (13), row highlight radius (5), and subtle popup elevation.
- Left-align labels; align real shortcut hints to the right. Do not invent shortcuts.
- Include hover, keyboard focus, disabled, and error states. Do not present unfinished features as working actions.
- Prefer native system menus when integrated properly. Do not describe app-rendered transparency as native macOS glass.

## Behavior
Renaming is inline in the active document tab: Enter saves, Escape or clicking elsewhere cancels; failed saves retain the edit for retry. Tab-closing actions save before discarding edits and stop on failure. Preserve shared collaboration sessions unless explicitly closing them.

## Verification
Use meaningful behavior tests and inspect layout when rendering tools are available. Clearly distinguish automated verification from real macOS/Windows visual testing.

## Tab groups
- Apply the shared menu style explicitly inside every submenu, including inputs and action rows; do not rely on inherited framework defaults.
- Group-name inputs use 13-point text, a minimum 28-point height, and 8-point horizontal / 4-point vertical padding. Create and Remove actions use the same full-width menu row as other commands.
- Group labels and grouped tabs use the primary blue theme tokens with light text; active and hover states use the corresponding darker brand tokens.
- Dragging a local tab onto another creates a named group or joins the target's existing group. Show a visible drop-target outline. Dropping outside a tab cancels grouping without changing the document.
- Group layout follows the approved screenshot: one continuous muted-primary-blue band, inline group label (13 points, 16-point horizontal padding), and lighter rounded member tabs inset 4 points horizontally / 7 vertically. Use `TAB_GROUP_BG`, `TAB_GROUP_TAB`, and `TAB_GROUP_TAB_HOVER` tokens.
- Native window dragging is restricted to empty title-bar space. Tab/group regions never initiate a window drag. Dropping a grouped tab onto empty tab-strip space removes it from its group; dropping onto the canvas cancels.

## File navigation
- The plus control opens a switchable, closable tab named "New file", never a popup. Follow the supplied reference: centered content up to 880 points wide, creation pills for supported file types, a 40-point search field, and recent-file rows with thumbnails, locations, and relative timestamps. Use 13-point text and the 8-point spacing scale. Keep background document autosave and undo intact.
- Drafts appear immediately below Recents and are separate from user projects. New files created from the New file tab start in Drafts.
- Cmd+Shift+T (Ctrl+Shift+T on Windows) reopens local closed tabs in reverse order for the current workspace/session, preserving pending edits before navigation.
- Library search shows distinct project, folder, and file results with location context. Project search is scoped to that project, including its nested folders.

## Canvas focus mode
- View → Show UI toggles editor panels and toolbars together, preserving the independent sidebar preference. Keep document tabs, safety banners, and a 96×28-point Show UI button accessible. Cmd/Ctrl+Backslash restores the interface.

## Pages and Layers sidebar
- Page rows share the layer row height (32 points) and square hover/selection corners.
- Pages and Layers headers toggle their section content, with a directional chevron. Collapsing Pages reclaims its list height for Layers. Header search/add controls remain separate click targets and expand their section when used.
- Collapse/expand preserves the active page, selection, and document content.

- Collapsing Layers docks its header at the sidebar bottom and gives Pages the remaining scrollable height. Expanding Layers restores the shared layout. Find and Dev views retain their own space.
