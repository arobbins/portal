---
paths:
  - "src/components/table.rs"
  - "src/components/table/**"
  - "src/listing.rs"
  - "src/admin/pages/*_page.rs"
  - "src/pages/styleguide/tables.rs"
  - "assets/css/components/table.css"
---

# Tables and list pages

- Columns are `Column` consts built with `.sortable(key)` / `.number()` /
  `.date()` / `.wide_only()` / `.truncated()` / `.grow()` (takes the spare
  width: long text); the `table` component renders the header from them.
- Rows use `table_row` + `table_row_heading` for the row's main cell (give
  it `href` to make the whole cell the row's one link; never make the
  whole row clickable, so other cells stay selectable) + `table_cell`, each
  given its `Column`, so alignment and phone visibility follow the column.
  `table_detail_row(columns, …)` after a row spans every column with
  details that belong to it (a list under the row; plain text on phones).
- Props: required `caption` (`caption_hidden` to hide it visually),
  `sorting`, `empty`, `density`, `layout: TableLayout::Stacked` for rows
  that become cards on phones, `sticky_header`.
- List pages read `?q&sort&dir&page` with `listing::ListQuery<K>`
  (`K: SortKey`), which builds the sort links, page links and the `FindX`
  action input, so never parse those params by hand.
