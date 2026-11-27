; Tree-sitter fold query for Rust buffers.
;
; Registered automatically by plugin/define as rust-mode's fold query;
; each @fold capture is a foldable range the gutter offers to collapse.

(block) @fold
(declaration_list) @fold
(field_declaration_list) @fold
(enum_variant_list) @fold
(match_block) @fold
(use_list) @fold
(macro_definition) @fold
