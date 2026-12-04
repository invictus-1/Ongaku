# Sidebar

The left navigation, with two groups: Library (accent) and Audiobooks (book). Settings sits at the bottom.

- Provide `active` and `onSelect(id)`, and optionally `items` (defaults to `Ongaku.nav`, each `{id, label, icon, group, count?}`) and `search` (an element, usually `SearchField`).
- It is `sidebar-w` wide and collapses to 64px icons when the window is narrower than 900px. Don't add more than two groups.
