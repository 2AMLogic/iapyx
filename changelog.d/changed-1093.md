- The workbench's Copy JSON export no longer carries the fields that no
  panel of the page shows: `module_candidates`; `total_tokens`,
  `trivia_tokens`, `top_node_kinds` and `top_token_kinds` under `syntax`;
  `exprs` and `stmts` under `elaboration.counts`; the `definitions` array;
  and, on the entries under `elaboration.instances[]`, `parent_id`,
  `element`, `port_direction`, `value_kind`, `object_count` and
  `body_lowered`. The crate no longer counts or sorts them on each run.
  Every other field of the export is unchanged.
