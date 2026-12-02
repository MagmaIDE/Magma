; Tree-sitter highlight query for Slint buffers.
;
; Registered automatically by plugin/define as slint-mode's highlight
; query; capture names resolve to faces through the scope-face table.
; Captures land in query order and the later span paints over the earlier
; one, so the generic identifier fallback comes first.

; ── Fallback ──────────────────────────────────────────────────────────────

(simple_identifier) @variable

; ── Comments ──────────────────────────────────────────────────────────────

[
  (line_comment)
  (block_comment)
] @comment

; ── Literals ──────────────────────────────────────────────────────────────

(string_value) @string
(escape_sequence) @string
(color_value) @constant
(bool_value) @constant

[
  (int_value)
  (float_value)
  (physical_length_value)
  (length_value)
  (duration_value)
  (angle_value)
  (percent_value)
  (relative_font_size_value)
  (easing_kind_identifier)
] @constant

(reference_identifier) @variable

; ── Types ─────────────────────────────────────────────────────────────────

(builtin_type_identifier) @type
(user_type_identifier) @type

(type
  [
    (type_list)
    (anon_struct_block)
  ]) @type

(typed_identifier type: (_) @type)

; ── Functions and callbacks ───────────────────────────────────────────────

(function_call name: (_) @function)
(callback name: (_) @function)
(callback_alias name: (_) @function)
(callback_event name: (_) @function)
(function_definition name: (_) @function)
(function_declaration name: (_) @function)

(purity) @keyword
(function_visibility) @keyword
(property_visibility) @keyword

; ── Properties and members ────────────────────────────────────────────────

(property name: (simple_identifier) @property)
(binding_alias name: (simple_identifier) @property)
(property_assignment property: (simple_identifier) @property)
(struct_field_definition name: (simple_identifier) @property)
(anon_struct_assignment member: (simple_identifier) @property)
(member_access member: (expression (simple_identifier) @property))

(component id: (_) @variable)
(component_definition name: (_) @type)
(enum_definition name: (_) @type)
(enum_block (user_type_identifier) @constant)
(struct_definition name: (_) @type)
(state_definition name: (simple_identifier) @variable)
(simple_indexed_identifier name: (simple_identifier) @variable)
(expression (simple_identifier) @variable)
(argument) @variable

; ── Operators ─────────────────────────────────────────────────────────────

(binary_expression op: (_) @operator)
(unary_expression op: (_) @operator)

[
  (comparison_operator)
  (mult_prec_operator)
  (add_prec_operator)
  (unary_prec_operator)
  (assignment_prec_operator)
] @operator

[
  ":="
  "=>"
  "->"
  "<=>"
] @operator

; ── Punctuation ───────────────────────────────────────────────────────────

[
  ";"
  "."
  ","
  ":"
] @punctuation

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation

(property
  [
    "<"
    ">"
  ] @punctuation)

; ── Attributes ────────────────────────────────────────────────────────────

[
  (linear_gradient_identifier)
  (radial_gradient_identifier)
  (conic_gradient_identifier)
  (radial_gradient_kind)
] @keyword

(image_call "@image-url" @keyword)
(tr "@tr" @keyword)
(markdown "@markdown" @keyword)
(keys "@keys" @keyword)
(animate_option_identifier) @keyword

; ── Keywords ──────────────────────────────────────────────────────────────

(exported_definition "export" @keyword)
(export_statement "export" @keyword)

(import_statement
  [
    "import"
    "from"
  ] @keyword)

(import_type "as" @keyword)

(component_definition "component" @keyword)
(component_modifier "inherits" @keyword)
(interface_definition "interface" @keyword)
(implement_statement "implement" @keyword)
(property "property" @keyword)
(callback "callback" @keyword)
(function_definition "function" @keyword)
(function_declaration "function" @keyword)
(global_definition "global" @keyword)
(struct_definition "struct" @keyword)
(enum_definition "enum" @keyword)
(slot_declaration "slot" @keyword)

(if_statement "if" @keyword)

(if_expr
  [
    "if"
    "else"
  ] @keyword)

(ternary_expression
  [
    "?"
    ":"
  ] @keyword)

(for_loop
  [
    "for"
    "in"
  ] @keyword)

(let_statement "let" @keyword)
(return_statement "return" @keyword)
(animate_statement "animate" @keyword)
(changed_event "changed" @keyword)

(states_definition "states" @keyword)

(state_definition "when" @keyword)

(transitions_definition "transitions" @keyword)

(in_out_transition
  [
    "in"
    "out"
    "in-out"
  ] @keyword)
