; Tree-sitter fold query for Go buffers.
;
; Registered automatically by plugin/define as go-mode's fold query.

(block) @fold
(field_declaration_list) @fold
(interface_type) @fold
(import_declaration) @fold
(const_declaration) @fold
(var_declaration) @fold
(literal_value) @fold
(communication_case) @fold
(expression_case) @fold
