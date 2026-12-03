# Test coverage

This checklist maps each section and table row of
[`docs/language.md`](../docs/language.md) to the test programs that exercise
it. Names without a directory are `tests/run/NAME.12am` (with `NAME.out`);
`fail/NAME` is `tests/fail/NAME.12am` (with `NAME.err`); `panic/NAME` is
`tests/panic/NAME.12am` (with `NAME.err`); `plan/NAME` is
`tests/plan/NAME.12am` (with `NAME.plan`); `loops/NAME` is
`tests/loops/NAME.12am` (with `NAME.loops`). A program of `tests/run` with a
`NAME.stats` file has its `MIDNIGHT_GPU=stats` lines checked on a device,
and one with a `NAME.split` file has the loops it splits checked. Every
program gets the commands of its `NAME.drive` file, or none; one with a
`NAME.queries` file has its answers of `query` and `resource` checked, and
one with a `NAME.frames` file has its answers and captures checked on a device.

Every expected output was worked out by hand from the reference. Where the
reference is ambiguous or silent, the reading a test relies on is listed under
[Assumptions](#assumptions), and the test that isolates it is named there.
The expected output of the `cores_*` programs is what each prints on one
thread, read against its source; every run on several threads must give
the same.

Counts: 404 programs in `tests/run` (plus 4 helpers in `tests/run/lib`),
464 in `tests/fail`, 111 in `tests/panic`, 18 in `tests/plan`, 48 in
`tests/loops`, 17 in `tests/json`, 11 in `tests/session`, 3 in
`tests/assets`, and 176 PNGs in `tests/png`.

## A first program, The model

| Construct | Files |
| --- | --- |
| The first program (two systems, a filtered query, `Time.dt`, three ticks) | `system_first_program` |
| Everything is a value: copied on assignment | `value_copy_lists`, `value_copy_strings`, `value_copy_structs`, `fn_params_are_copies` |
| An `Entity` handle can outlive its entity; `alive?` | `entity_handles`, `entity_dead_handle` |

## Lexical structure

| Construct | Files |
| --- | --- |
| Newline ends a statement; no end inside `( )` and `[ ]` | `lex_continuation` |
| Continuation after a binary operator, a comma, `=`, a compound assignment operator | `lex_continuation` |
| Continuation when the next line begins with `.` | `lex_continuation` |
| Comments: whole line, trailing, `#` inside strings | `lex_comments` |
| Identifiers: lowercase or `_` start, digits, `_` | `lex_names` |
| Function and method names ending in `?` and `!` | `lex_names`, `fn_question_bang_names`, `fn_mutual_recursion`, `struct_methods` |
| `a!=b` is `a != b` | `lex_names` |
| Conditional operator written with spaces after a `?` name | `lex_names`, `fn_question_bang_names`, `fn_mutual_recursion` |
| Keywords are reserved, `gpu`, `strict` and `render` included | `fail/syntax_keyword_as_variable`, `fail/syntax_gpu_reserved`, `fail/syntax_strict_reserved`, `fail/render_as_keyword` |
| Built-in names can't be redefined | `fail/builtin_type_redefined`, `fail/builtin_compact_type_redefined`, `fail/builtin_name_redefined_constant`, `fail/window_builtin_window`, `fail/window_builtin_color`, `fail/window_builtin_event`, `fail/input_builtin_names` |
| `Int` literals: `42`, `1_000_000`, `0xff`, `0b1010` | `lex_int_literals`, `tos_int`, `const_expressions` |
| `Float` literals: `3.14`, `1_000.5`, `1e-3`, `2.5e6` | `lex_float_literals`, `tos_float` |
| `Bool` literals | `types_basic`, `ops_logic` |
| String literals, double and single quoted | `lex_string_escapes`, `lex_string_single` |
| List literals, `[]` | `lex_list_literals` |
| Escapes `\n` `\t` `\\` `\"` `\#` (printed) | `lex_string_escapes` |
| Escapes `\r` `\0` `\e` (checked through `length`, `bytesize`, `==`; never printed) | `lex_string_escapes`, `str_escape_lengths` |
| Interpolation `#{expr}` with every basic type, expressions, calls | `lex_interpolation` |
| Nested interpolation, string literals and `}` inside an interpolation | `lex_interpolation_nested` |
| Single-quoted strings: taken as written, only `\'` and `\\` | `lex_string_single` |

## Types

| Construct | Files |
| --- | --- |
| `Int`: 64-bit, `+ - *` and negation wrap on overflow | `types_int_wrap` |
| `Int`: `**` wraps; smallest Int divided by -1 wraps | `types_int_wrap_power`, `types_int_wrap_division` (assumptions 9, 10) |
| `Float`: 64-bit IEEE 754 | `types_basic`, `ops_float_inexact`, `ops_float_special` |
| `Bool`, `String` (UTF-8) | `types_basic`, `str_length_bytesize` |
| `Entity` | `entity_operations`, `entity_handles` |
| `[T]` for every value type `T` | `types_list_elements`, `tos_list`, `list_include` |
| struct, component, event, enum as value types (variable, field, parameter, list element) | `struct_fields_lists`, `component_as_value`, `struct_like_event`, `enum_basics`, `fn_param_types` |
| Tags and resources are not value types | `fail/tag_in_variable`, `fail/tag_as_field_type`, `fail/resource_as_value`, `fail/resource_as_field_type` |
| Types written for fields, parameters and optional return values; locals inferred | `vars_creation`, `fn_declared_return`, `fn_return_inference` |
| Int to Float: arithmetic with a Float | `conv_int_to_float`, `ops_int_float_mixing` |
| Int to Float: assignment to a Float variable (plain, compound, annotated) | `conv_int_to_float`, `vars_creation` |
| Int to Float: assignment to a Float field (struct, component, resource), defaults, constructor arguments | `conv_int_to_float`, `struct_construct` |
| Int to Float: Float argument (function, `Math`, operator method, `clamp`) | `conv_int_to_float`, `math_functions`, `struct_operators`, `num_clamp` |
| Int to Float: returned from a function that returns Float | `conv_int_to_float`, `fn_int_to_float_return` |
| Int to Float: list literal with an Int among Floats; `push`, element write | `conv_int_to_float`, `conv_list_elements`, `tos_list` |
| Int to Float: list literal of only Ints where `[Float]` is expected | `conv_list_literal` (assumption 5) |
| Int to Float: branches of `if`/`unless`/`case` used as a value | `conv_int_to_float`, `if_expression`, `unless_expression`, `case_expression` |
| Int to Float: `==` and `!=` between an Int and a Float | `conv_int_to_float`, `ops_equality` |
| Float to Int only through `to_i`, `floor`, `ceil`, `round` | `num_conversions`, `fail/assign_float_to_int_variable`, `fail/type_argument_float_to_int` |
| No truthiness | `fail/cond_if_not_bool`, `fail/cond_elsif_not_bool`, `fail/cond_while_not_bool`, `fail/cond_until_not_bool`, `fail/cond_unless_not_bool`, `fail/cond_ternary_not_bool`, `fail/cond_modifier_not_bool`, `fail/cond_modifier_unless_not_bool` |

### Compact field types

| Construct | Files |
| --- | --- |
| `Float32` field: stored rounded to 32 bits, reads as Float | `compact_float32`, `compact_holders`, `layout` |
| `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32` fields: boundary values stored and read back as Int | `compact_int_fields` |
| Compact fields in a struct, component, resource and event; defaults | `compact_int_fields`, `compact_holders` |
| Arithmetic on values read happens at 64 bits | `compact_int_fields`, `compact_holders`, `compact_lists` |
| `pos.x += vel.dx * Time.dt` on `Float32` fields | `compact_holders` |
| Lists with compact elements (`[UInt8]`, `[Int16]`, `[UInt16]`, `[Int32]`, `[Int8]`, `[UInt32]`, `[Float32]`): fields, annotated variables, parameters; index, write, `push`, `pop`, `+`, iteration, `to_s` | `compact_lists`, `compact_float_lists` |
| `[Float32]` and `[Float]` are different types | `compact_float_lists`, `fail/list_float32_to_float`, `fail/list_float_to_float32`, `fail/list_float32_argument`, `fail/list_uint8_to_int` |
| Compact types not allowed for variables, parameters, return values | `fail/compact_variable`, `fail/compact_float32_variable`, `fail/compact_parameter`, `fail/compact_return` |
| A constant that does not fit is a compile error | `fail/compact_default_too_big`, `fail/compact_default_negative_unsigned`, `fail/compact_constructor_too_big`, `fail/compact_constructor_keyword_too_small`, `fail/compact_assign_too_big`, `fail/compact_assign_int16_too_big`, `fail/compact_uint16_too_big`, `fail/compact_int32_too_big`, `fail/compact_uint32_negative`, `fail/compact_list_literal_too_big`, `fail/compact_list_push_too_big`, `fail/compact_list_element_assign_too_big`, `fail/compact_constant_expression_too_big`, `fail/compact_named_constant_too_big` |
| A computed value that does not fit is a runtime error | `panic/compact_*` (see [Runtime errors](#runtime-errors)) |

## Variables and values

| Construct | Files |
| --- | --- |
| Created by first assignment, keeps its type; annotated forms; `[]` with an annotation | `vars_creation` |
| A variable belongs to its block and nested blocks | `vars_scoping`, `if_statement`, `loop_while` |
| A name is free again once its block has ended | `vars_scope_reuse` |
| Using a variable after the block that created it | `fail/scope_after_if`, `fail/scope_after_while`, `fail/scope_after_do_block`, `fail/scope_block_param_after_block` |
| Block parameters must not reuse a name in scope; sibling blocks may reuse one | `vars_scoping`, `fail/block_param_in_scope`, `fail/block_param_nested_reuse`, `fail/block_param_reuses_function_param`, `fail/block_param_query_reuse`, `fail/block_param_duplicate` |
| Assigning a value of another type to a variable | `fail/assign_different_type`, `fail/assign_float_to_int_variable`, `fail/assign_compound_float_to_int` |
| Assignment copies: lists, nested lists | `value_copy_lists`, `ops_list` |
| Assignment copies: strings | `value_copy_strings` |
| Assignment copies: structs holding lists, strings, structs | `value_copy_structs`, `struct_fields_lists` |
| Place: a local variable, its fields and elements (`path.points[0].x`) | `place_kinds`, `struct_fields_lists`, `list_index_write` |
| Place: a query `every` parameter, whole and by field | `place_kinds`, `query_terms`, `each_field_writes_immediate`, `component_entity` |
| Place: `entity[Component]`, whole and by field | `place_kinds`, `entity_operations` |
| Place: `Resource.field`, and fields and elements of it | `place_kinds`, `resource_fields` |
| Read-only: function and method parameters, `self` | `fail/readonly_function_param`, `fail/readonly_function_param_field`, `fail/readonly_method_param`, `fail/readonly_self_field`, `fail/readonly_self_dot_field` |
| Read-only: constants | `fail/readonly_constant`, `fail/readonly_constant_field`, `fail/readonly_constant_element`, `fail/readonly_constant_in_function`, `fail/const_assigned_twice` |
| Read-only: block parameters of `on`, list iteration, counting loops | `fail/readonly_on_param`, `fail/readonly_on_param_whole`, `fail/readonly_list_iteration_param`, `fail/readonly_list_iteration_param_field`, `fail/readonly_each_with_index_param`, `fail/readonly_counting_param`, `fail/readonly_upto_param` |
| Anything read out of the world is a copy (`h = e[Health]`, `saved = pos` inside each, a resource field) | `place_world_copies`, `refcount` |

## Expressions

| Operator or rule | Files |
| --- | --- |
| Calls, members, indexing, `A::B` bind tightest | `ops_precedence`, `ops_unary_minus` |
| `!` | `ops_logic`, `ops_precedence` |
| `**`: right-associative, tighter than unary minus; `-2 ** 2`, `(-2) ** 2`, `2 ** 3 ** 2`, Float powers, `2.0 ** -1` | `ops_power`, `ops_precedence` |
| Unary `-`; `-1.abs`, `-x.abs`, `-1.upto(1)` | `ops_unary_minus`, `loop_receivers`, `struct_operators` (`-@`) |
| `*`, `/`, `%` on Ints and Floats | `ops_arithmetic`, `ops_int_division`, `ops_modulo` |
| `+`, `-` | `ops_arithmetic` |
| `<`, `<=`, `>`, `>=` on numbers | `ops_compare_numbers`, `ops_int_float_mixing` |
| `<`, `<=`, `>`, `>=` on strings | `ops_compare_strings` (assumption 7) |
| Comparisons do not chain | `fail/comparison_chain` |
| `==`, `!=` on Int, Float, Int vs Float, Bool, String, enum, list, nested list, struct, component value, event value, entity, `Entity.none` | `ops_equality`, `struct_equality_to_s`, `entity_handles` |
| `&&`, `\|\|` short-circuit | `ops_logic` |
| `c ? a : b`, nesting, low precedence | `ops_ternary`, `ops_precedence` |
| Each adjacent pair of precedence levels | `ops_precedence` |
| Assignment is a statement | `fail/syntax_assignment_as_expression` |
| `+=`, `-=`, `*=`, `/=`, `%=` on Int and Float; `+=` on String and list; struct operators | `ops_compound_assign`, `struct_operators`, `str_concat_repeat` |
| Compound assignment through fields, list elements, resource fields, components; the place is located once | `ops_compound_places` |
| Integer division rounds toward negative infinity, all sign combinations | `ops_int_division` |
| `%` takes the sign of the divisor, all sign combinations | `ops_modulo` |
| Float `%` with negative operands | `ops_float_modulo` (assumption 6) |
| Int and Float mixing gives Float | `ops_int_float_mixing` |
| `Int ** Int` is an Int | `ops_power` |
| Inexact Float arithmetic (`0.1 + 0.2`) | `ops_float_inexact` |
| Float division by zero: `Infinity`, `-Infinity`, `NaN` | `ops_float_special`, `num_nan`, `tos_float_special` |
| `+` joins strings and lists; `*` repeats them (`"-" * 20`, `[0] * 64`) | `ops_string`, `ops_list`, `str_concat_repeat` |
| Operands and arguments evaluated left to right | `eval_order`, `eval_keyword_args` |
| Right-hand side evaluated before the place is written; `a += f` reads `a` first | `eval_assignment` |
| `if` as an expression | `if_expression`, `fn_last_expression`, `fn_declared_return`, `fn_recursion` |
| `unless` as an expression | `unless_expression`, `fn_last_expression` |
| `case` as an expression | `case_expression`, `case_enum_exhaustive`, `enum_case_value`, `case_expression_argument` (assumption 20) |
| Branch types must agree; `if` needs an `else` to be a value | `fail/type_if_branches`, `fail/type_case_branches`, `fail/type_ternary_branches`, `fail/value_if_without_else` |
| Operand type errors | `fail/type_operands`, `fail/type_operands_logical`, `fail/type_operands_not`, `fail/type_operands_negate_string`, `fail/type_operands_repeat_count`, `fail/type_operands_struct_no_operator`, `fail/type_operands_operator_method_argument`, `fail/type_operands_struct_on_right`, `fail/type_operands_list_concat`, `fail/type_equality_different_types`, `fail/type_index_not_int`, `fail/compare_bools`, `fail/compare_structs`, `fail/compare_enums` |

## Control flow

| Construct | Files |
| --- | --- |
| `if` / `elsif` / `else` statements | `if_statement` |
| `then` forms: `if … then … else … end`, `elsif … then`, `unless … then` | `if_then` |
| `unless` with and without `else` | `unless_statement`, `if_then` |
| Modifier `if` / `unless` on `puts`, `print`, assignment, compound assignment, calls, element assignment | `modifier_forms` |
| Modifier on `return` and `return value` | `modifier_return`, `fn_recursion`, `fn_mutual_recursion` |
| Modifier on `break`, `next`, `emit` | `modifier_break_next_emit`, `break_*`, `next_*` |
| `while` | `loop_while` |
| `until` | `loop_until` |
| `loop do` | `loop_loop` |
| `case` over an Int | `case_int` |
| `case` over a String | `case_string` |
| `case` over a Bool | `case_bool` |
| `case` over an enum; several candidates per `when`; `else` | `case_enum`, `enum_case` |
| Enum `case` with no `else` covering every variant | `case_enum_exhaustive`, `enum_case`, `enum_case_value` |
| Enum `case` missing variants names them | `fail/case_enum_missing_variants`, `fail/case_enum_missing_one` |
| `case` value or candidate of a wrong type | `fail/case_value_float`, `fail/case_value_struct`, `fail/type_case_when` |
| `times` with and without a parameter, `0.times` | `loop_times` |
| `upto` to the largest `Int` and `downto` to the smallest stop there, with `next` in the body | `count_to_the_end` |
| `upto`, `downto`, empty ranges | `loop_upto_downto` |
| Receivers: variable, expression, `xs.length`, negative literal | `loop_receivers`, `ops_unary_minus` |
| List `each` | `loop_list_each` |
| `each_with_index` | `loop_each_with_index` |
| List iteration walks the list as it was when the loop started | `loop_list_snapshot` |
| Updating in place by index | `loop_update_by_index` |
| A `do` block written on one line | `loop_do_one_line` |
| `break` in `while`, `until`, `loop` | `break_basic_loops` |
| `break` in `times`, `upto`, `downto` | `break_counting` |
| `break` in list `each`, `each_with_index` | `break_list_each` |
| `break` in a query `every` | `break_query_each`, `each_deferred_break_return` |
| `break` in `on` | `break_on`, `event_break_next` |
| `break` leaves only the nearest loop | `break_nested`, `loop_loop` |
| `next` in `while`, `until`, `loop` | `next_basic_loops` |
| `next` in `times`, `upto`, `downto` | `next_counting` |
| `next` in list `each`, `each_with_index` | `next_list_each` |
| `next` in a query `every` | `next_query_each`, `query_nested`, `each_deferred_despawn` |
| `next` in `on` | `next_on`, `event_break_next`, `event_combat` |
| `next` continues only the nearest loop | `next_nested` |
| `break` / `next` outside a loop | `fail/break_outside_loop`, `fail/next_outside_loop` |
| `do` blocks only on the loop forms | `fail/do_block_not_loop`, `fail/do_block_on_function` |

## Functions

| Construct | Files |
| --- | --- |
| Parameter types required; parameters read-only | `fn_param_types`, `fail/syntax_param_without_type`, `fail/readonly_function_param` |
| Parameters of type Int, Float, String, Bool, enum, struct, list, Entity | `fn_param_types` |
| Last expression is the return value | `fn_last_expression` |
| Early `return`, with and without a value | `fn_early_return`, `modifier_return`, `loop_loop` |
| Return type inferred: Int, Float, String, Bool, list, struct, enum, nothing | `fn_return_inference` |
| Declared return types | `fn_declared_return`, `fn_empty_list_return` (assumption 19) |
| Recursive functions declare their return type (direct, mutual) | `fn_recursion`, `fn_mutual_recursion`, `struct_recursive_list`, `fail/recursion_direct_no_type`, `fail/recursion_mutual_no_type` |
| Zero-parameter `def` and zero-argument calls: declared and called without parentheses; empty `()` rejected | `fn_no_paren_calls`, `bare_calls_and_return_spawn`, `loop_until`, `fail/def_empty_parens`, `fail/call_empty_parens`, `fail/call_empty_parens_loops_arity`, `fail/call_empty_parens_window_images` |
| Calls with arguments use parentheses; zero-argument constructors keep `()` | `fn_calls_functions`, `bare_calls_and_return_spawn`, `fail/syntax_call_without_parentheses` |
| A local, `self` field, or zero-parameter `self` method hides a zero-argument function; calling it with `()` reports the shadow | `fn_local_shadows_function`, `fail/shadow_zero_arg_call`, `fail/unknown_function_local_variable` |
| Use before definition | `fn_use_before_definition`, `const_scopes` |
| Functions may query, spawn, despawn, emit, receive events, use resources | `fn_world_access`, `query_in_functions`, `resource_systems` |
| Arguments are copies | `fn_params_are_copies`, `value_copy_lists` |
| No overloading: one definition per name | `fail/duplicate_function`, `fail/duplicate_system_function` |
| Wrong number or kind of arguments | `fail/args_function_count`, `fail/args_function_too_few`, `fail/args_function_no_params`, `fail/args_method_count`, `fail/args_builtin_count`, `fail/type_argument`, `fail/type_argument_float_to_int` |
| Return type mismatches | `fail/type_return`, `fail/type_return_statement`, `fail/type_return_inconsistent`, `fail/type_return_missing_value` |
| A function that returns nothing used as a value | `fail/void_as_value`, `fail/void_in_expression` |

## Declaring data

| Construct | Files |
| --- | --- |
| Struct: positional and keyword construction, defaults, `Vec2()` | `struct_construct`, `struct_defaults` |
| Struct: defaults of every constant-expression kind | `struct_defaults` |
| Struct: construction errors | `fail/args_constructor_count`, `fail/args_unknown_keyword`, `fail/args_repeated_keyword`, `fail/args_missing_field`, `fail/args_missing_field_positional`, `fail/args_mixed_positional_keyword`, `fail/type_argument_constructor`, `fail/default_not_constant`, `fail/type_field_default` |
| Struct: methods, fields in scope, `self`, `value.name`, `value.name(args)` | `struct_methods`, `lex_names` |
| Struct: methods cannot modify the receiver | `struct_methods`, `fail/readonly_self_field`, `fail/readonly_self_dot_field` |
| Struct: operator methods `+ - * / %` and `-@` | `struct_operators`, `ops_compound_assign` |
| Struct: provided `==` and `to_s`, not redefinable | `struct_equality_to_s`, `tos_struct`, `fail/struct_redefines_to_s`, `fail/struct_redefines_equality` |
| Struct: can't contain itself except through a list | `struct_recursive_list`, `fail/struct_contains_itself`, `fail/struct_contains_itself_mutual` |
| Struct: field and nested field assignment, structs in lists | `struct_fields_lists` |
| Enum: declaration one per line and several per line | `enum_basics`, `enum_case`, `enum_case_value` |
| Enum: `==`, `!=`, `case`, `to_s` | `enum_basics`, `enum_case`, `case_enum` |
| Component: declared, constructed and used like a struct, methods included | `component_as_value`, `component_entity` |
| Component: at least one field | `fail/component_no_fields` |
| Tag: attached, removed, checked, used as a filter | `tag_basics`, `query_filters` |
| Tag: has no value | `fail/tag_constructed`, `fail/tag_in_variable`, `fail/tag_indexed`, `fail/tag_as_field_type`, `fail/query_tag_as_term` |
| Resource: defaults, read and written from top level, functions, systems | `resource_fields`, `resource_systems`, `place_kinds` |
| Resource: every field needs a default; not a value; fields only | `fail/resource_field_no_default`, `fail/resource_as_value`, `fail/resource_as_field_type`, `fail/syntax_resource_method` |
| Event: declared and constructed like a struct; empty body | `struct_like_event`, `event_types_independent` |
| Constants: every type, built from earlier constants | `const_basics` |
| Constants: every constant-expression kind | `const_expressions`, `math_constants` |
| Constants: visible in functions, systems, methods, field defaults | `const_scopes` |
| Constants: can't be changed; rules for defining them | `fail/readonly_constant*`, `fail/const_assigned_twice`, `fail/const_in_function`, `fail/const_not_constant_expression`, `fail/const_uses_later_constant`, `fail/const_uses_variable` |
| Duplicate definitions | `fail/duplicate_type`, `fail/duplicate_type_kinds`, `fail/duplicate_field`, `fail/duplicate_variant`, `fail/duplicate_method`, `fail/duplicate_parameter`, `fail/duplicate_system` |

## Entities

| Construct | Files |
| --- | --- |
| `spawn` with component values (statement, assignment, typed declaration, `return spawn …`, postfix `if`/`unless`); returns the handle | `entity_spawn_forms`, `entity_operations`, `bare_calls_and_return_spawn` |
| `spawn` with bare type names: a tag, a component with all defaults | `entity_spawn_forms`, `component_entity` |
| Bare zero-argument `spawn` in any non-constant expression | `entity_spawn_forms`, `bare_calls_and_return_spawn` |
| `spawn` with command parentheses, `spawn()`, and nested `spawn` with arguments rejected | `fail/command_parens`, `fail/spawn_nested_parens`, `fail/spawn_nested_bare` |
| Listing a type twice; non-components; bare component without defaults | `fail/spawn_type_twice`, `fail/spawn_tag_twice`, `fail/spawn_non_component`, `fail/spawn_bare_no_defaults`, `fail/spawn_bare_partial_defaults` |
| `e[Health]` as a place | `entity_operations`, `place_kinds` |
| `e[Health] = Health(5)` | `entity_operations`, `each_field_writes_immediate` |
| `e.has?(Health)` for components and tags | `entity_operations`, `tag_basics` |
| `e.add(…)`: attach; replace one already present | `entity_operations`, `refcount` |
| `e.add(…)` with bare type names | `entity_add_bare`, `tag_basics`, `fail/add_bare_no_defaults` |
| `e.remove(…)`: detach; absent ones ignored | `entity_operations`, `tag_basics` |
| `e.despawn` | `entity_operations`, `entity_handles` |
| `e.alive?` | `entity_operations`, `entity_handles` |
| `Entity.none` | `entity_dead_handle`, `entity_handles`, `entity_to_s` |
| Handles stored in components, structs and lists; compared | `entity_handles`, `event_combat`, `types_list_elements` |
| A new entity never revives an old handle | `entity_handles`, `entity_dead_handle`, `entity_to_s`, `panic/component_stale_handle` |
| Dead handle: `has?` is false; `add`, `remove`, `despawn` do nothing | `entity_dead_handle`, `each_deferred_order` |
| `e[C]` when dead or missing `C` is a runtime error | `panic/component_*` |
| Entity `to_s`: index and generation, generation after reuse, `Entity(none)` | `entity_to_s` (assumption 1) |
| Non-component arguments | `fail/add_non_component`, `fail/remove_non_component`, `fail/has_non_component`, `fail/index_non_component`, `fail/index_component_wrong_value` |

## Queries

| Construct | Files |
| --- | --- |
| One term, several terms, one block parameter per term | `query_terms` |
| A component parameter is a view: field writes and whole assignment change the world | `query_terms`, `place_kinds`, `each_field_writes_immediate` |
| `Entity` as a term; `every Entity do \|e\|` visits every entity | `query_terms`, `query_filters` |
| `each` works as a normal identifier alongside `.each` for lists and `every` for queries; `every` is reserved | `each_as_identifier`, `fail/syntax_every_as_variable`, `fail/query_each_migration`, `fail/query_each_with`, `fail/query_each_without`, `fail/query_each_do` |
| `with:` one type and a bracketed list | `query_filters`, `tag_basics` |
| `without:` one type and a bracketed list | `query_filters`, `tag_basics`, `system_first_program` |
| `with:` and `without:` together; components as filters | `query_filters` |
| Compile-time checks | `fail/unknown_component_query_suggest`, `fail/unknown_tag_filter_suggest`, `fail/query_tag_as_term`, `fail/query_non_component`, `fail/query_resource_term`, `fail/query_filter_non_component`, `fail/query_unknown_filter`, `fail/query_repeated_type`, `fail/query_repeated_in_filter`, `fail/query_with_and_without_same`, `fail/query_param_count`, `fail/query_param_count_too_many`, `fail/query_param_count_none`, `fail/query_no_terms` |
| Visit order is deterministic | `query_order_deterministic` |
| A loop on several cores gives what visiting in that order gives | see [Several cores](#several-cores) |
| Visit order for one component set spawned in sequence | `query_order_spawn` (assumption 2) |
| Queries at the top level, in functions, in systems | `query_in_functions`, `query_terms`, `system_first_program` |
| Nested queries | `query_nested`, `each_deferred_despawn`, `each_deferred_nested` |
| `World.count(…)` with terms and filters | `query_count`, `tag_basics` |
| `World.count` with no arguments | `query_count`, `entity_spawn_forms` |
| `World.count` errors | `fail/count_tag_as_term`, `fail/count_non_component`, `fail/unknown_world_method_suggest` |

## Structural changes inside `every`

| Rule | Files |
| --- | --- |
| Outside a query: immediate (top level, functions, systems, list iteration, counting loops, `while`, `on`) | `each_only_queries_defer`, `system_structural_changes`, `entity_operations` |
| `spawn` inside `every` is queued; the entity is alive with no components yet; the running query does not visit it | `each_deferred_spawn` |
| `despawn` inside `every` is queued; the entity is still alive | `each_deferred_despawn`, `system_structural_changes` |
| `add` and `remove` inside `every` are queued; removed components still present | `each_deferred_add_remove` |
| `has?`, `e[C]`, `World.count` and other queries see the world as it was | `each_deferred_spawn`, `each_deferred_despawn`, `each_deferred_add_remove` |
| Applied in order | `each_deferred_order` |
| Applied when the OUTERMOST `every` finishes | `each_deferred_nested` |
| Includes code in functions called from the block | `each_deferred_nested`, `fn_world_access` |
| Field writes are immediate | `each_field_writes_immediate`, `each_deferred_add_remove` |
| `break`, `next`, `return` out of `every`: the queue is applied when the outermost `every` is left | `each_deferred_break_return`, `refcount` |
| The changes a loop on several cores queues are applied in the order one thread makes them in | `cores_queued`, `cores_function` |

## Systems and ticks

| Construct | Files |
| --- | --- |
| A system: own locals, `return` ends it early | `system_order` |
| `World.tick` runs every system once in source order | `system_order`, `system_first_program`, `require_systems` |
| Systems are not called by name; names share a namespace with functions | `fail/system_called`, `fail/system_called_with_parens`, `fail/duplicate_system_function`, `fail/syntax_system_with_parameters` |
| `World.run` until a tick in which `World.stop` was called has finished | `world_run_stop`, `exit_code_zero` |
| `World.stop` has no effect outside `World.run` | `world_run_stop` |
| `World.tick` / `World.run` during a tick is a runtime error | `panic/world_*` |
| `World.tick` / `World.run` in the body of an `every` is a compile error, or a runtime error through a function | `fail/world_tick_in_each`, `panic/world_tick_in_each`, `panic/world_run_in_each` |
| `Time.tick`: ticks completed, `0` during the first tick, read-only | `time_fields`, `time_default_dt`, `fail/readonly_time_tick` |
| `Time.dt`: starts at `1.0 / 60`, writable | `time_default_dt`, `time_fields`, `system_first_program` |
| `Time.elapsed`: goes up by `Time.dt` at the end of each tick, read-only | `time_fields`, `time_default_dt`, `fail/readonly_time_elapsed` |
| `render system`, `gpu render system`, `strict gpu render system`: run after simulation, read-only over simulation state, require `Window.open`, modifier ordering | `render_alpha`, `render_alpha_gpu`, `examples/drift`, `examples/flock`, `fail/render_header_*`, `fail/strict_render_system_not_gpu`, `fail/render_without_window`, `fail/render_readonly_writes`, `fail/render_readonly_effects`, `fail/render_gpu_forbidden`, `fail/render_uncalled_mixed` |
| `Time.alpha`: interpolation fraction in `[0, 1]` inside render systems and render-only helpers, read-only, rejected outside render and in constants | `render_alpha`, `render_alpha_gpu`, `examples/drift`, `examples/flock`, `fail/render_only_in_sim`, `fail/render_alpha_assign`, `fail/render_alpha_const` |
| System header clauses (`, when:`, `, layer:`, `, camera:`, `, filter:`) on all six system forms: uniform leading comma, immediate source-order CPU evaluation, `when: false` short-circuiting and skipped GPU dispatches (`MIDNIGHT_GPU=stats`), `Time.alpha` in render clauses, `plan`/`loops`, runtime errors, and purity/type/simulation diagnostics | `when_modes`, `when_gpu` (`.stats`), `when_render` (`.draws`), `when_gpu_render_stats` (`.stats`), `view_layers_and_clauses` (`.draws`), `examples/sparks` (`.draws`, `.stats`), `examples/drift` (`.draws`), `plan/when_guard`, `loops/when_guard`, `panic/when_sim_panic`, `panic/when_div_zero`, `panic/when_render_panic`, `fail/when_*`, `fail/system_clause_missing_comma`, `fail/system_clauses_sim`, `fail/system_clauses_types`, `fail/system_clauses_purity` |
| The `, blend:` clause on render systems: a constant `Blend` (a named constant too), not evaluated at run time, reset to `Blend::Over` for every system, `blend: Blend::Over` compiled as no clause, a light system's forbidden draws; diagnostics | `light`, `blend_over`, `blend_over_is_no_clause`, `fail/light_names`, `fail/light_clause`, `fail/blend_twice`, `fail/light_draws` |
| Decoupled `World.run`: fixed-timestep simulation accumulator decoupled from variable display refresh rate and hidden-workspace pacing | `window_keeps_time`, `window_decoupled_run` |

## Driving

| Construct | Files |
| --- | --- |
| `MIDNIGHT_DRIVE` read by every program; a missing file stops a windowless program at its end | `only_programs_with_a_window_read_the_window_variables`, `a_program_without_a_window_is_driven` |
| A driven program runs no tick a command did not let run, before `Window.open` and after a close included | `a_program_without_a_window_is_driven`, `input_keys`, `input_focus`, `drive_errors` (`tick` lines after `World.run`) |
| When the commands run out, ticks run freely; a program whose `World.run` ends by `World.stop` runs until it calls it | `a_program_without_a_window_is_driven` |
| When the program ends, a pending `tick` is answered and the commands up to the next one are carried out | `a_program_without_a_window_is_driven`, `drive_answers`, `query_end` |
| `query`: terms, `Entity`, `with:`, `without:`, bracketed lists; rows in visiting order over several tables; `from` within and past the count; more than 100 rows; no rows | `query_values` |
| Values in rows: `Float32` and `[Float32]` by the 32-bit rule, NaN, `Int` past 2^53, strings with control characters and non-ASCII text, lists, nested structs, enums, entities, `Color` | `query_values`, `json/query` |
| A query after a despawn and queued changes, at the end, and after `exit` inside an `each` | `query_values`, `query_end` |
| A query on several threads, and of a column on the device, with `stats` counting the download | `query_values` (`thread_programs`), `query_gpu` (`gpu_programs`, `gpu_stats_match_expected`) |
| `resource`, and one with no fields | `query_values`, `json/query` |
| Every error of `query` and `resource`, and the first in the line when two apply | `query_errors` |
| The errors that name what a program has: components and tags in declared order, a tag with ` (tag)`, resources without the built-in ones, `none` | `query_errors`, `session/refusals` (a window program), `session/never_ticks` |
| A command of the window while none is open: without a window, before `Window.open`, after a close, after the program ends | `a_program_without_a_window_is_driven`, `drive_errors` |
| `quit` in a file: a windowless `World.run` ended, nothing after it read; `quit` followed by anything | `quit_world_run`, `drive_errors` |

### A session

| Construct | Files |
| --- | --- |
| `MIDNIGHT_DRIVE=-` reads standard input; a session's answers are a file's | `session_programs`, `session_refuses_every_drive_error` |
| Rule 1: every command error refused with the file's message, changing nothing the commands after it see; `resize` and `scale` check before they change | `session_refuses_every_drive_error`, `session/refusals` |
| Rule 2: `ready` before the first line and after each, comments and empty lines included, `1 tick` and `N bytes out`; none after `quit` or a run-time error; the count of bytes splits standard output exactly | `session_programs` (`session/comments`, `session/runtime_error`), `session_live` |
| Rule 3: the program waits at its end; `query` and `tick` after the end, `tick N` with 0 ticks; a program that never ticks | `session/ended`, `session/never_ticks`, `session_live` |
| Rule 4: the end of input ends the program at once, windowless and with a window; a last line without a line break | `session_end_of_input`, `session/comments` |
| `quit` before the end (status 0) and after `exit(3)` (status 3) | `session/quit_before_end`, `session/quit_after_end` |
| A debug build after refusals of every kind ends with no sanitizer report and no live buffer | `session_programs` (debug, `session/refusals`) |
| `capture` refused with no device, and into a file that can't be written; the captures after it those of a file | `session/capture`, `session_capture` (GPU mode) |
| The session's lines in JSON | `session_programs` (both forms), `json/session` |

### `midnight session` and `midnight drive`

| Construct | Files |
| --- | --- |
| `session start`, `drive` with one command, several, `-`, a refusal, `quit`, a program stopping with an error; `list` of two sessions; `stop` | `session_commands` |
| Names: in use, not a name (given and from the file), none running, two and no `--session`, a stale session after its holder is killed | `session_commands` |
| `awake` refused; a program that writes no `ready` in time; usage errors with status 2 | `session_commands` |
| A caller's `MIDNIGHT_FORMAT=json` without `--format` holds a text session; `--format json` of the four commands and `session_error` | `session_commands` |
| `--idle`; `stop` of a program in a long `tick` within six seconds | `session_commands` |
| A window program: `info` kept as `headless,info`, an empty `MIDNIGHT_WINDOW` headless, `LD_LIBRARY_PATH` removed | `session_commands` |
| A sessions directory of mode 0755 refused; a socket path of 101 bytes refused | `session_commands` |
| The program of a holder killed with `SIGKILL` ends within a second (Linux) | `session_commands` |
| The holder survives the call that started it: an ordinary Bash tool call, a confined `claude -p`, the evals' wrapper | by hand, spec 0012's slice 2 gate |
| The skill's form and its commands | `skill_is_short_and_works` |

## JSON output

| Construct | Files |
| --- | --- |
| `--format text` and `json` on seven commands (`check`, `build`, `run`, `plan`, `loops`, `assets`, `tidy`); usage errors | `format_takes_one_word_on_five_commands`, `tidy_json_contract_and_errors` |
| The first line, on the streams the text uses; each line one object with `kind` | `json_programs`, `compiler_messages_in_json`, every test below |
| `error` and `errors`: messages, labels, notes, files, whole spans with lines, columns and bytes; at most 20 | `fail_programs_in_json`, `json/check_*` |
| `cant_read`, `no_flags`, `c_compiler`, `build_directory`; `cant_write` and `cant_run` by their text alone | `compiler_messages_in_json` |
| `transfer`, `loop`, `asset` and `assets` | `plan_and_loops_in_json`, `assets_match_expected`, `json/plan`, `json/loops`, `json/assets` |
| `tidy_change` and `tidy` (`midnight tidy --format json`, `--check`, errors) | `tidy_json_contract_and_errors` |
| `MIDNIGHT_FORMAT`: `json`, `text`, any other value; `run --format json` and `--format text` | `the_format_variable_takes_one_word`, `run_passes_the_format` |
| Every program's standard output unchanged and its standard error the same in JSON | `programs_in_json` |
| `answer` of every command, `drive_error`, `drive_unopened`, `unknown_word`, `window_opened` | `drive_errors`, `drive_answers`, `query_errors`, `only_programs_with_a_window_read_the_window_variables`, `json/drive_window` |
| `format` 2; `ready`, `refused`, a page of `draws` with `count` and `from`, `quit` | `json/session`, `json/drive_window`, `session_programs` |
| Optional `"turn"` on `Image` (`"cw"` or `"ccw"`, `"flip_y"` false) and optional `"angle"` on `"rect"` and `"image"` draws | `json/rotation`, `session/rotation`, `programs_in_json` |
| Optional `"render": true` on `transfer` and `loop`; `render [ALPHA]` answer with `"alpha"` | `json/render_plan`, `json/render_loops`, `json/render_run`, `session/render`, `programs_in_json` |
| `session`, `session_listed`, `session_error` | `session_commands` |
| `threads`, `threads_split` | `splits_match_expected`, `only_programs_that_split_read_the_threads_variable` |
| `gpu_device`, `gpu_strict`, `stats`, the `.frames` answers | `gpu_stats_match_expected`, `window_frames` (GPU mode) |
| `runtime_error` | `programs_in_json` (`tests/panic`), `json/runtime_error` |
| `gpu_error`, `window_error`, `out_of_memory` (the runtime's and the pool's), `buffers_alive` | `lines_no_program_writes_on_demand` |
| Strings: escapes, control characters, non-ASCII text, a command that is not UTF-8 | `json/check_files`, `json/drive_window`, `json/query` |
| The `Float32` rule, in `draws`, `query` and `resource` | `float32_text_round_trips`, `json/drive_window` |
| `gpu_device` with no device, `gpu_cpu_block` | `programs_in_json` (`MIDNIGHT_GPU=off,info`) |
| `window_event` | not covered in JSON: only a shown window writes it; its text is covered by `window_shown` |

## The window

Every program here runs headless with the commands of its `.drive` file.
The tests named in the suite are in `tests/suite.rs`; the window-mode ones
run inside `tests/window/compositor.sh`.

| Construct | Files |
| --- | --- |
| `Window`, `Color`, `WindowResized`, `WindowClosed` are built in and can't be declared | `fail/window_builtin_window`, `fail/window_builtin_color`, `fail/window_builtin_event` |
| A program that names `Color` alone has no window; `Color`'s fields, the default alpha, a plain value, a field of a component | `color`, `color_hex` |
| `Color.hex("#RGB" \| "#RGBA" \| "#RRGGBB" \| "#RRGGBBAA")`: standalone, constants, field defaults, written `Image` palettes, split loops, `gpu system`, `strict gpu system`, and compile-time errors | `color_hex`, `color_hex_gpu`, `color_hex_window`, `fail/color_hex`, `fail/color_hex_calls`, `fail/color_hex_palette` |
| `Gradient` and `Blend` are built in and can't be declared | `fail/window_builtin_gradient`, `fail/window_builtin_blend` |
| Color helpers `c.scale(f)`, `Color.lerp(a, b, t)`, `c.with_alpha(a)`: rounding ties away from zero, clamping past both ends, NaN and infinite factors, extrapolating `t`, alpha kept, constants, field and resource defaults, an `Int` factor; split loops on several cores | `color_helpers` (`.split`, `thread_programs`) |
| The color helpers in a plain and a strict GPU system, on the device and with `strict-cpu`: strict bytes those of the CPU, plain ties exact, no wait added | `color_helpers_gpu` (`.stats`, `gpu_programs`) |
| The names other toolkits give the color helpers; their argument counts, keywords and types; a `Float` alpha; `c * f`, `c + d`; the label of an unknown method of the type `Color` names `Color.lerp` | `fail/color_helper_names`, `fail/color_helper_calls`, `fail/color_hex_calls` |
| `Gradient.down`, `right`, `out`: a constant, a local, a field of a component and a resource, a list element, a parameter and a result; `==`, `!=`, `to_s`; `query` and `resource` in text and JSON | `gradient_values` (`.queries`), `gradient_leaves_match_between_text_and_json` |
| A gradient's fields are not readable or writable; it stands only in a shape's color slot (`Draw.text`, `Draw.image`, `Window.background` refuse it); its constructors take two colors; `Gradient(…)`, other directions and kinds, `Draw.gradient` and its kin | `fail/gradient_values`, `fail/gradient_names` |
| `Blend` and the `blend:` clause: a named constant holding `Blend::Add`; `blend: Blend::Over` compiles to the program without the clause | `light` (constant `LIGHT`), `blend_over`, `blend_over_is_no_clause` |
| A component of `Color` out of range is the error of any `UInt8` | `frame_bytes` (the colors of 256 ticks, wrapped with `% 256` where they would not fit) |
| The fields of `Window`: 0 before a window is opened, the sizes asked for headless, kept after a close; `background` starts black and is assigned, also a field of it | `window_fields` |
| Assigning a field other than `background` is a compile error | `fail/window_readonly_size` |
| An unknown member of `Window` | `fail/window_unknown_member` |
| `Window.open?` | `window_fields`, `window_loop`, `window_events` |
| The fields read in a GPU system and in an independent `each`, with the values of the tick | `window_gpu` |
| `Window.open` takes a `String` and two `Int`s, and has no value | `fail/window_open_arguments`, `fail/window_open_value` |
| `Window.open` in the body of an `each`, and in a GPU system, is a compile error | `fail/window_open_in_each`, `fail/window_open_in_gpu` |
| `Window.open` during a tick, through a function inside an `each`, with a window open, with a size less than 1 or more than 8192 | `panic/window_open_in_tick`, `panic/window_open_in_each`, `panic/window_open_twice`, `panic/window_open_too_narrow`, `panic/window_open_too_tall` |
| A window opened again after it was closed | `window_twice`, `window_runs_out`, `frame_sizes` |
| `WindowResized` once for any number of changes before a tick, none when the sizes come back; the fields change when the tick begins and not before | `window_events`, `window_fields`, `frame_sizes`; with a window: `window_resized` |
| `WindowClosed`: the window is gone when the tick begins, seen by every `on` of that tick | `window_events`; with a window: `window_closes` |
| Emitting a built-in event is a compile error | `fail/window_emit_builtin` |
| Closing the window ends `World.run`, after one last tick | `window_events`, `window_runs_out`, `examples/window`; with a window: `window_closes` |
| A loop of the program's own on `Window.open?` | `window_loop` |
| Ticks keep real time while a window is shown: 120 ticks at 60 Hz, at 144 Hz, on a workspace that is not shown (manual `World.tick` and decoupled `World.run`) | `window_keeps_time`, `window_decoupled_run` |
| A frame for each tick, of the pixel size, filled with the background, alpha ignored | `frame_sizes`, `frame_bytes`; `frames_are_the_colors_painted` |
| Every byte of a color is exact in a frame, on every device | `frame_bytes`, `window_frames` on hardware and `llvmpipe`; `frames_are_the_colors_painted` |
| A frame shown in a window is the frame captured | `window_shown` |
| `MIDNIGHT_WINDOW`: `headless`, `info`, an unknown word; read by a program with a window only | `only_programs_with_a_window_read_the_window_variables`; `info` of a shown window: `window_shown`, `window_keeps_time` |
| No window can be shown: built without the flags, `MIDNIGHT_GPU` has `off`, no display found | `a_window_built_without_the_flags_runs_headless`, `a_window_that_cannot_be_shown_is_an_error` |
| `resize`, `scale` (halves rounded up), `close`, comments, blank lines and spaces; the answers | `window_events`, `window_fields`, `drive_answers` |
| When the commands run out the window is closed, and ticks then run freely | `window_runs_out`, `frame_bytes`, `frame_sizes` |
| `capture`: before the first tick the frame `Window.open` showed, then the frame of the last tick, its size, `N ticks`, the CRC-32 of its pixels; a PNG of fixed codes | `frame_sizes`, `frame_bytes`; `window_frames`, `png_files_are_read` |
| Every wrong command stops the program with its file and line: unknown, wrong arguments, `resize` or `scale` out of range, a frame larger than 8192, `capture` with no file, no window, no device | `drive_errors` |
| `resize` or `scale` in a program that is not headless | `window_shown_takes_no_resize` |
| A `capture` to a file that can't be written; a file of commands that can't be opened | `window_frames`, `drive_errors` |
| Commands from a named pipe, with a window shown | `window_shown` |
| `Window.open(..., resizable: Bool)`, `Window.resizable?`, `, fixed` / `"resizable":false` info & JSON, `midnight tidy` stripping of `Window.resizable?()`, and tiling-WM auto-float | `window_resizable`, `window_resizable_info_and_json`, `window_fixed_floats_in_tiling_wm`, `tidy_fixes_every_rule_and_is_idempotent`, `fail/window_open_resizable`, `examples/catch` |
| Without `MIDNIGHT_GPU_FLAGS` or `MIDNIGHT_WINDOW_FLAGS`: one line from `midnight`, headless `capture` works with `MIDNIGHT_GPU_FLAGS` alone (no SDL 3), and without `MIDNIGHT_GPU_FLAGS` the program runs headless and captures nothing | `a_window_built_without_the_flags_runs_headless`, `window_headless_capture_without_sdl` |

## The view

| Construct | Files |
| --- | --- |
| `View.fit`, `View.integer` (whole physical pixel scaling + small-framebuffer fallback), `View.expand`, `View.reset`, `View.width`, `View.height`, `View.scale`, `View.letterbox`, `View.filter`, `Filter::Crisp`/`Pixel`/`Smooth`, `resource View` refusal, `midnight tidy` on `View.*()`, and bad-size panic | `view_scaling`, `panic/view_bad_size`, `loops/view_effects`, `fail/view_and_camera`, `fail/view_render_and_gpu`, `query_errors`, `tidy_fixes_every_rule_and_is_idempotent`, `examples/catch`, `examples/drift` |
| Unified `Mouse` view-space mapping (`Mouse.x`, `Mouse.y`, `Mouse.inside?`, `MousePressed`/`MouseReleased`, unclamped letterbox clicks, synthetic blur/close releases, lifecycle defaults) | `view_mouse` |
| `Camera2D` value struct, exact 64-bit `world_x`/`world_y`/`view_x`/`view_y` (trig & non-trig linkage, split loops), `zoom <= 0` panic, non-finite `NaN` propagation, degenerate render omission, GPU-block/component rejection, and `Time.alpha`-interpolated `camera:` clause | `camera2d_math`, `camera2d_view`, `panic/camera2d_zero_zoom`, `loops/view_effects`, `fail/view_and_camera`, `fail/view_render_and_gpu`, `view_render_shapes`, `examples/drift` |
| Coarse `layer:` and per-draw `z:` sorting across all 6 `Draw.*` shapes (written-order evaluation, either order with `angle:`, `-0.0 == +0.0`, `±Infinity`, `z: NaN` omission, multi-core `Run::Cores` + TSan, zero-download GPU span interleaving, compile errors & toolkit hints) | `view_layers_and_clauses`, `view_z_sort`, `view_z_cores` (`thread_programs`, `tsan_programs`), `view_z_gpu_interleave` (`.draws`, `.stats`), `loops/view_z_cores`, `panic/draw_z_before_angle`, `fail/draw_z_form`, `fail/draw_z_gpu`, `examples/drift` |
| 2D GPU renderer & reference renderer (`View` letterboxing, alpha-0 background fill without upload inflation, scissor clipping, rotated `Camera2D`, `Filter::Crisp`/`Pixel`/`Smooth` analytic AA & premultiplied 2×2 filtering with zero sheet bleed/dark halos, all 4 `(MN_TEXT, MN_IMAGES)` bind-group permutations, multi-chunk `records_send` flush) | `view_render_shapes`, `view_render_text`, `view_render_images`, `view_render_all` (`.stats`), `examples/catch`, `examples/drift` in `window_drawn` (software & hardware, 4 scales); `window_records_flush_restores_state`; `tests/render/mod.rs` unit tests |
| `draws` text & JSON (`format: 3`) view headers, per-page `View.state(...)` / `"states"`, `, z:` / `"z"`, and strict round-trip verification | `programs_in_json`, `tests/json_lines/mod.rs` unit tests, `src/bin/midnight-eval/draws.rs` unit tests |

## Drawing

Every program here has a `.draws` file, which `draws_match_expected`
requires headless with `MIDNIGHT_GPU=off` in both build modes. In GPU
mode, `window_drawn` holds every capture that follows a `draws` to the
reference renderer, `tests/render/mod.rs`, at four scales.

| Construct | Files |
| --- | --- |
| The four statements, their numbers kept as 32-bit `Float`s, `Int` arguments, shapes outside the window | `draw_shapes`, `examples/shapes` |
| A size of zero, a negative `width`, `height` and `radius`, a NaN in each position, `Infinity`, `-0.0`, a number in exponent form | `draw_shapes`; pixels: `shapes_that_cover_nothing` |
| `Draw` is built in, not a value, has no fields; a draw is a statement with its parentheses and every argument by position | `fail/draw_as_value`, `fail/draw_arguments` |
| A program that names `Draw` has a window; a variant named `Draw` gives none | `draw_window`; `a_variant_named_like_a_built_in_gives_no_window` |
| Where a draw may stand: a `render system`, `gpu render system`, and render-only helper `def`s (rejected in simulation systems, top-level code and `on`) | `draw_places`, `draw_order`, `fail/render_only_in_sim`, `fail/render_readonly_effects` |
| The frame: rendered by render systems (lazily on demand in headless mode on `draws`/`capture`/`render [ALPHA]`; `Window.open` begins an empty frame; `exit` mid-tick does not render half-mutated state) | `draw_order`, `draw_window`, `render_alpha`, `render_alpha_gpu`, `render_lazy_stats`, `render_exit_unrendered`, `session/render`, `render_post_exit_and_gpu_error_in_session` |
| A draw with no window open evaluates its arguments and is dropped; a window opened again | `draw_window` |
| Order: systems in source order, statements in theirs, entities in visiting order; an argument that draws comes first | `draw_order`, `draw_mixed` |
| A program that draws and opens no window | `fail/draw_without_window` |
| The names of other toolkits, unknown members, a color first, `Draw.sprite` and other toolkit names; `Draw.oval`, `Draw.ellipse_rotated`, the polygon, curve and capsule families, an `Ellipse` type and `draw_ellipse` | `fail/draw_shape_names`, `fail/draw_unknown_member`, `fail/draw_color_first`, `fail/draw_not_shapes`, `fail/draw_shape_toolkit_names` |
| Which pixels a shape covers: the examples, shared edges, a line one point wide, shapes far larger than the frame, the cut to the frame | the renderer's unit tests `the_examples_of_the_reference`, `rectangles_side_by_side_neither_overlap_nor_leave_a_gap`, `triangles_that_share_edges_cover_each_pixel_once`, `a_line_one_point_wide_is_one_row_or_column`, `shapes_far_larger_than_the_frame`, `a_frame_of_every_size_is_covered_by_its_own_rectangle`; on devices `draw_many`, `draw_huge` in `window_drawn` and `window_frames` |
| Color: the bytes as they are, the rule for a translucent draw, a pixel under translucent draws within one step of the rule for each | `the_color_rule`; `draw_layers`, `examples/shapes` in `window_drawn` |
| An opaque frame is the same bytes on every device | the `.frames` files of `draw_many` and `draw_huge`, in `window_frames` on hardware and `llvmpipe` |
| A draw in a GPU block: in the block, in an arm, after `next`; reached in one tick and not the next; several tables; a strict system; a block that only draws | `draw_gpu`, `draw_gpu_strict`, `draw_mixed`; on a device `gpu_programs` requires the `.draws` |
| A draw in a loop inside a GPU block, in its nested `each`, in a function a GPU system calls | `fail/draw_gpu_places` |
| A GPU block's draws stay on the device: no transfer after the first tick; `draws` brings them back, a download a table behind one wait | `draw_gpu_stats`, `examples/flock` (`.stats`), `draw_gpu_fetch` |
| A block that draws and does not fit the device runs on the CPU | `draw_unfit` |
| Draws on several cores, in the order of one thread | `draw_cores` (see [Several cores](#several-cores)) |
| A frame shown in a window is the frame captured, with draws | `window_shown` |
| Ticks keep real time with ten thousand shapes a tick | `window_keeps_time` |
| A headless window asked for no frame renders nothing | `draw_stats` |
| `draws`: the header with ticks, size and count, the background, one line a draw; before the first tick; in a program that never draws; after the program has ended; after a `resize` and a `scale` | `draw_none`, `draw_window`, `draw_shapes` |
| `draws` with an argument, with no window open | `drive_errors` |
| `draws` in pages of 100: the first, a middle, the last, past the end and past `INT64_MAX`, numbered among the draws listed where a GPU block's runs leave draws of nothing | `draws_from`, `draws_pages` (`draws_match_expected`, `gpu_programs`) |
| A frame of more than 100 draws listed whole in pages and rendered | `window_drawn`, `window_shown` (`flock`, `draw_many`) |
| With `MIDNIGHT_GPU=off`, `draws` works and `capture` captures nothing | `draws_match_expected`, `drive_errors` |
| Optional trailing `angle:` on `Draw.rect` and `Draw.image`: radians clockwise around center, `Int` angle, edge angles (`0.0`, `-0.0`, subnormal, `NaN`, `±Infinity`, negative, huge), rotated draw before `Window.open`, left-to-right argument order, ordinary code, functions, split loops, plain and strict GPU systems | `draw_angle` (`.draws`, `.split`), `panic/draw_image_angle_order`, `loops/rotation_cores`, `json/rotation`, `session/rotation`, `examples/drift` |
| Named-option and `angle:` form errors, duplicate `angle:`, unknown options (`rotation:`, `degrees:`, `pivot:`, `flip_x:`, etc.), 6 positional arguments on `Draw.rect`/`Draw.image`, `angle:` on `Draw.circle`/`Draw.line`/`Draw.triangle`/`Draw.text`, toolkit rotated draw and radian/degree hints | `fail/draw_angle_form`, `fail/draw_no_angle`, `fail/draw_image_form`, `fail/rotation_toolkit_hints` |
| Rotated pixels and all four `(MN_TEXT, MN_IMAGES)` bind-group permutations on devices and reference renderer | `rotate_rect_only`, `rotate_rect_text`, `rotate_image_only`, `rotate_all`, `examples/drift` in `window_drawn` (four scales) and `window_shown`; `tests/render/mod.rs` unit tests (`u32_sincosf_matches_spec_and_cancellation_vectors`, `turns_and_angles_are_read`, `all_eight_d4_orientations_on_non_square_image`, `zero_angle_short_circuit_at_scale_one_point_five`, `rotated_rect_and_opaque_image_cover_same_pixels_at_binary_scales`, `non_finite_angles_cover_nothing`, `huge_and_negative_angles`) |

### Ellipses, tapered lines, gradients and light

Every program here runs in `window_drawn` at four scales, in both build
modes, on hardware and `llvmpipe`, held to the reference renderer: light
with one unit more per covering light draw of the layer.

| Construct | Files |
| --- | --- |
| `Draw.ellipse(x, y, rx, ry, color)` with `angle:` absent, `0`, `-0.0`, subnormal, `NaN`, `Infinity`, 64 angles, `rx` equal to `ry`, thin ones, `rx` or `ry` not above zero; under all three filters, with and without a rotated `Camera2D`; in render systems, split loops, plain and strict GPU render systems | `taper_ellipse` (`.draws`), `taper_frames` (`.frames`), `oriented_quads`; `ellipses_and_tapered_lines_by_hand`, `smoothed_ellipses_and_tapered_lines_stay_within_a_pixel` |
| `Draw.ellipse`'s form: four numbers and a color, its angle by name, toolkit option names; options evaluated in written order (`z:` before `angle:`) | `fail/draw_ellipse_form`, `panic/draw_ellipse_z_order` |
| `Draw.line(…, end_width: w)`: end widths larger, smaller, equal and zero, one disc inside the other, ends at one point, 64 angles, sub-pixel offsets, the Crisp test between the discs; a line without `end_width:` is the line of 0.18 | `taper_ellipse` (`.draws`), `taper_frames` (`.frames`), `oriented_quads`; `draw_shapes` (its `.draws` unchanged) |
| `end_width:` on `Draw.line` only, once, by name, in written order with `z:`; `taper:`, `width2:`, `tip_width:`, `to_width:`, `end:`, `w2:`, `width_end:`; the label of an unknown option of `Draw.line` | `fail/draw_taper_options`, `panic/draw_end_width_order` |
| A tapered branch has no seam where two triangles have one | `taper_seam` (`.draws`), `a_tapered_line_has_no_seam` |
| Oriented quadrilaterals lose no pixel: lines, tapered lines, ellipses, rotated rectangles and images, triangles at 64 angles, sizes from below a pixel to larger than the viewport, every filter, a rotated camera; with `-DMN_RECORDS_CAP=4` | `oriented_quads` (`.draws`), `window_records_cap_keeps_oriented_quads` |
| Gradients in the color slot of every shape (rectangle, rotated rectangle, circle, ellipse, rotated ellipse, line, tapered line, triangle), `down`, `right` and `out`, opaque and translucent, every filter, a rotated camera; second stops whose bytes are a NaN's or an infinity's; degenerate boxes; pixels where `t` is NaN | `gradients` (`.draws`) |
| The exact paint and the dither: opaque gradients the same bytes on every device; a 480-pixel sky; equal stops, clear stops and the ends; `t`, `tq`, `V` and the bytes by hand for each shape and direction; the Bayer matrix; a solid draw, an image and text not dithered | `gradient_frames` (`.frames`), `frames_are_the_colors_painted`; `the_box_of_each_shape_by_hand`, `the_paint_of_a_gradient_by_hand`, `stops_paint_their_colors`, `the_dither_is_the_bayer_matrix`, `an_opaque_gradient_resets_the_tolerance`, `gradients_are_read`; the `.frames` files of 0.18 programs unchanged |
| Continuation records: 64 bytes for a tapered line or a triangle with a gradient; listed and counted once; pages that begin or end beside one; the `z:` sort; records caps 4 and 5; split loops (`MIDNIGHT_THREADS` settings, ThreadSanitizer); GPU and strict GPU render systems with branches, on the device and on the CPU, with no transfer | `gradient_records` (`.draws`, `.split`), `gradients`, `gradient_gpu_stats` (`.stats`), `window_records_cap_keeps_continuations`, `thread_programs`, `tsan_programs` |
| `midnight_strict.h` and `-DMN_GRADIENTS`, `midnight_srgb.h` and `-DMN_LIGHT`, only for programs that use them; the strict header's text is `s32_div` and `s32_sqrt` of `emit-wgsl`, the light header's table `docs/srgb.md`'s | `only_gradients_and_light_build_with_their_headers`; `src/srgb.rs` unit tests |
| Every combination of `MN_TEXT`, `MN_IMAGES`, `MN_GRADIENTS` and `MN_LIGHT` | `gradients`, `gradient_text`, `gradient_image`, `gradient_all`, `light`, `light_view`, `light_text`, `light_image`, `light_all`, `light_gradient_text`, `light_gradient_image`, `light_gradient_all`, with the 0.18 programs, in `window_drawn` and `window_shown` |
| The light step: every shape as a light draw, solid and with a gradient, under each filter, on the screen and through a rotated camera; lit layers with an opaque draw between; a light followed in its layer by an opaque system; 300 light circles on a pixel; light past full white; a light system whose `when:` is false | `light` (`.draws`, pages 40 and 340) |
| Light under a camera and with `View.fit` letterbox bars, which stay exact; in plain and strict GPU render systems and on cores; in a layer where another system draws with `z:` (light draws listed at `z: 0.0`); the strict smoothed rim of a light circle at 2,048 by 2,048; a lit layer with `-DMN_RECORDS_CAP=4` | `light_view`, `light_gpu` (`.draws`), `light_z` (`.draws`), `light_rim`, `window_records_cap_keeps_light` |
| The decode table and the encode rule; zero light keeps every byte, a sum of 1 or more gives 255, half a step of light gives the higher byte at 32 pixels of each 8×8 block; the light of a draw; light at the end of its layer; strict light coverage | `the_decode_table_is_the_formula`, `the_encode_rule_by_hand`, `the_light_of_a_draw_by_hand`, `light_lands_at_the_end_of_its_layer`, `strict_light_coverage_is_the_smoothed_coverage`, `light_states_are_read`; `src/srgb.rs` unit tests |
| Light makes no uploads of its own; a light system between two systems of one view state adds the uploads of the spans it splits | `light_stats` (`light_stats`, `light_split.captured.stats`) |
| `blend:` on a render system only, once, a constant; the unknown clauses `light:`, `additive:`, `blend_mode:`, `composite:`, `mode:`; `Blend` variants of other toolkits; `blend:` on a draw; `Draw.light`, `Draw.glow`, `Draw.blend` and its kin | `fail/light_names`, `fail/light_clause`, `fail/blend_twice`, parser unit tests |
| A light system draws no `z:`, text or image, in its body or in a `def` it reaches (with a note naming the light system and the call); a `def` that a system without light also calls | `fail/light_draws` |
| `draws` text and JSON: every gradient direction, `Draw.ellipse` with and without `angle:` and `z:`, `end_width:` with `z:`, `View.state(…, blend: Blend::Add)` and the return to `Blend::Over` across pages | `gradients`, `taper_ellipse`, `light` (`.draws`); `programs_in_json`; `draws_ellipses_and_tapered_lines_in_runtime_text`, `draws_gradients_in_runtime_text`, `draws_light_states_in_runtime_text`; `light_states_are_read_and_compared` (evals' harness) |
| A tree in the wind: tapered branches shaded round with `Gradient.out`, a `Gradient.down` sky, ground and hills, a sun's glow and glowing leaves as light, turned ellipses sorted by `z:`; its loops on cores | `examples/tree` (`.draws`) in `window_drawn` and `window_shown` |

### Text

| Construct | Files |
| --- | --- |
| `Draw.text`: an `Int` and a `Float` among its numbers; `"\n"` at the start, in the middle and at the end; `"\r\n"`, `"\t"`, `"\e"`, `"\0"`, `"`, `\\`, `"\#{"`, U+007F, U+0085; Latin-1 letters, `ð`, U+00A0, U+00AD, `€`, `→`, an emoji; an empty string; a `size` of zero, a negative one, a NaN in each number; a draw before `Window.open` whose argument prints | `text_draw` |
| Its arguments in the order written; a shape drawn by the function that gives the text comes before it | `text_order` |
| Text from top-level code, a system, an `each`, a function and `on`, among shapes | `text_places` |
| A string of 100,000 characters, listed whole | `text_long` |
| `draws` in JSON: `text` between the position and the size, with JSON's escapes | `json/run_text`; every text program in `run_both_forms` |
| A loop that draws text runs on one core for its `String`, a literal or interpolated | `loops/text_each` |
| Text drawn beside a split loop: the same `draws` for every number of threads | `text_cores` in `thread_programs`, `splits_match_expected` |
| The form of its arguments: by name, color first, text first or second, a size left out, the count; one error a statement | `fail/draw_text_form` |
| A text that is not a `String`, told to interpolate by name or with `…`; other arguments in the same pass | `fail/draw_text_types` |
| `Draw.text` in a GPU block, in a loop and the nested `each` of one, in a function a GPU system calls | `fail/draw_text_gpu` |
| The names other toolkits use: members of `Draw`, functions, `Text` and `Label` constructed or spawned; a program's own `Text` and `draw_text` | `fail/draw_text_names`, `fail/draw_text_hints`, `fail/draw_text_own_names` |
| A program that draws text and opens no window | `fail/draw_text_without_window` |
| A game that draws text and shapes and reads the keyboard | `examples/catch` |
| `runtime/font.txt`: its header, 191 glyphs of 6 by 12 in order of code point, the replacement as drawn; the table `midnight_font.h` holds the same bits | `font_file_is_the_font` |
| Which pixels text covers: characters and lines share their bounds; a size of 12 at a scale of 1 is the font pixel for pixel; sizes that make `u` inexact; the replacement glyph and `ð`; `"\n"` at the start, twice and at the end; a NaN, a size of zero and a negative one; a draw of text read back from `draws` | the renderer's unit tests `characters_and_lines_share_their_bounds`, `a_size_of_twelve_at_a_scale_of_one_is_the_font`, `sizes_that_make_u_inexact`, `the_replacement_glyph_and_eth`, `line_breaks`, `text_that_covers_nothing`, `text_is_read` |
| Text on devices: sizes 12, 24, 48 and inexact ones, whole, half and other positions, several lines, the replacement glyph, `ð`, translucent text over and under shapes; every size from 5 to 28 points and a sixth more; a game's frames | `text_pixels`, `text_sizes`, `examples/catch` in `window_drawn` (discrete GPU, RADV, `llvmpipe`, four scales) and `window_shown` |
| Rendering a frame with text makes the uploads the frame makes without it | `text_stats` with `text_stats_shapes` |

### Images

| Construct | Files |
| --- | --- |
| Built-in names `Image` and `Sheet` cannot be declared | `fail/image_builtin_names` |
| `Image(path)`, `Sheet(path, w, h)` and written `Image(w, h, colors, rows)` declarations; top-level constants only, valid constant expressions (`SHEET[i]`, `.first`, `.last`, `.flip_x`, `.flip_y`, `Image()`) | `image_values`, `image_written`, `image_members`, `fail/image_decls`, `fail/image_decls_place` |
| `Image` as a value: variables, fields of structs/components/resources/events, lists, parameters, return values, `==`/`!=`, `to_s`, `Image()`, default all-zero value | `image_values`, `image_empty_only`, `image_no_window` |
| `Image` members (`width`, `height`, `flip_x`, `flip_y`, `turn_cw`, `turn_ccw`, `turn_180`) and `Sheet` members (`frames`, `columns`, `rows`, `first`, `last`, `[i]`, negative indexes); `Sheet` is a name, not a value | `image_members`, `image_turn`, `fail/sheet_members`, `fail/sheet_usage`, `fail/image_turn_aliases` |
| Quarter turns on `Image` (`.turn_cw`, `.turn_ccw`, `.turn_180`): all 8 D4 orientations, non-commutativity with flips, `.width`/`.height` swap on non-square images (runtime, constants, sheet frames, GPU), canonical `to_s`/`draws`/`query`/`resource` in text and JSON, aliases and sheet turn errors | `image_turn` (`.draws`, `.queries`), `fail/image_turn_aliases`, `json/rotation`, `session/rotation`, `examples/drift` |
| `Draw.image(x, y, image, scale, color)`: `Int` and `Float` arguments, top-left placement, scale, tint, translucent images, mirrors, sheet frames, `Image()`, scale <= 0, `NaN`, draw before `Window.open`, argument order | `image_draw`, `image_order`, `image_written` |
| `Draw.image` form errors, type errors, toolkit hints (`Draw.sprite`, `load_image`, `Sprite`, `Texture`, `flip_h`, `length`, `next`, etc.), and drawing without opening a window | `fail/draw_image_form`, `fail/draw_angle_form`, `fail/draw_image_types`, `fail/draw_not_shapes`, `fail/image_toolkit_names`, `fail/image_toolkit_members`, `fail/draw_image_no_window` |
| Written pictures: row count, row width, palette length (1..16), `.` transparent, hex digits `0`–`9` / `a`–`f` / `A`–`F`, out-of-range digit, non-literal / escaped rows | `image_written`, `fail/image_written` |
| PNG reader (`src/png.rs`, `src/inflate.rs`, `docs/png.md`): all 162 valid PngSuite files match `tests/png/expected.txt` (size and texel CRC-32), all 14 corrupt files match their error, truncation at every byte length and 100,000 fixed-seed fuzz inputs never panic; unsupported/non-PNG formats | `png_suite_is_read`, `src/png.rs` unit tests, `fail/image_formats` |
| Limits: image dimensions (1..8192), cell division and bounds, 33,554,432 texels (128 MiB) on `llvmpipe` and hardware, 4,096 declarations; device storage-buffer limit message | `fail/image_limits`, `fail/sheet_cells`, `the_limit_of_texels`, `the_limit_of_image_declarations`, `lines_no_program_writes_on_demand` |
| `Draw.image` in a GPU block: bounded sheet indexes, unbounded sheet indexes (wait), mirrors, `Image` fields, `==` on `Image`, no `image.width`/`height` in GPU blocks | `image_gpu`, `image_gpu_unbounded`, `fail/image_gpu_width`, `gpu_programs` |
| `Draw.image` on several cores: independent `each` with `Draw.image`, quarter turns and `angle:` splits cleanly; `midnight loops` gives no reason | `image_cores`, `draw_angle` (`thread_programs`, `splits_match_expected`), `loops/image_cores`, `loops/image_list`, `loops/rotation_cores` |
| `draws`, `query`, `resource` and `session` with images in text and JSON | `json/run_images`, `json/rotation`, `session/images`, `session/rotation`, `programs_in_json`, `session_programs` |
| `midnight assets` (text, JSON, `--write DIR [--scale N]`): declaration order, total texels, sheet frame PNGs, scaling; `midnight_images.bin` matches reported texels; missing file error identical across commands; declaring an image without a window builds without `MIDNIGHT_WINDOW_FLAGS` | `assets_match_expected`, `assets_writes_its_images`, `images_are_the_files`, `missing_image_same_error_on_every_command`, `image_no_window_built_without_window_flags`, `json/assets` |
| Which pixels an image covers: unit scale, fractional scale, mirrors, quarter turns, rotation, sheet frames, integer tint, translucent blending, clipping, extreme 8192-wide tiny scale (binary search), `Image()`, zero/negative/`NaN` scale | `tests/render/mod.rs` unit tests; `image_draw`, `image_written`, `image_extreme`, `image_gpu`, `image_empty_only`, `rotate_image_only`, `rotate_all`, `examples/moths`, `examples/drift` in `window_drawn` (four scales) and `window_shown` |
| Rendering a frame with images makes the uploads the frame makes without them | `image_stats` with `image_stats_shapes` |
| Example programs with sheet animation, mirroring, quarter-turned tiles, angled sprites/rects, PNG and written pictures | `examples/moths`, `examples/drift` |
| Eval harness: `draws` parses `Draw.image`, quarter turns and `angle:`, and grading copies declared assets | `tests/harness/draws.rs`, `src/bin/midnight-eval/draws.rs` unit tests |

## Keyboard and mouse

Every program here runs headless with the commands of its `.drive` file,
and on several threads as `thread_programs` runs it where it has a loop
that can be split. The window-mode tests run inside
`tests/window/compositor.sh`, with input from `tests/window/input.c`.

| Construct | Files |
| --- | --- |
| The ten names are built in and can't be declared | `fail/input_builtin_names` |
| A program that names `Keyboard`, `Mouse` or one of the six events has a window; `Key` or `MouseButton` alone gives the enums; an enum variant spelled like a built-in name does not count | `source::tests::names_that_give_the_built_ins` (unit); `a_variant_named_like_a_built_in_gives_no_window` |
| `Key` has 105 variants in the order of USB usage numbers, `MouseButton` five, the same as the runtime's | `source::tests::keys_and_buttons_match_the_runtime` (unit); the layouts and counts asserted by every generated program with a window |
| `Keyboard.down?`, `pressed?` and `released?` across ticks; a tap between two ticks; two taps between two ticks; held, then up and down again | `input_keys` |
| `KeyPressed` and `KeyReleased` across several keys in one tick, each in the order they happened | `input_keys` |
| `Mouse.down?`, `pressed?`, `released?`; `MousePressed` and `MouseReleased` across several buttons in one tick; every button | `input_mouse` |
| The position in points, with fractions, in the events and in the fields; where the pointer was at each press and release | `input_mouse` |
| `Mouse.inside?` after a move, after `mouse leave` (the position kept), during a drag past the edge (negative and too large), and after a `resize` that leaves the pointer outside | `input_mouse` |
| The wheel summed over several commands, with fractions, and cleared the tick after; `scroll 0 0` | `input_mouse` |
| Before a window opens nothing is held, pressed or released, and the wheel is 0 | `input_keys` (its first tick) |
| Opening: the first tick begins with `WindowFocused` and `focused?` true, the pointer outside at 0, 0 | `input_focus`, `input_mouse`, `input_events` |
| A loss of focus releases every key, then every button, in the order of the enums, with their events and `released?`; `WindowUnfocused`; the pointer and buttons go on without the focus | `input_focus` |
| A gain of focus: `WindowFocused`; a key held across the loss is not down until pressed again | `input_focus` |
| A close releases what is held without `WindowUnfocused`; `focused?` and `inside?` false; nothing held in the ticks after it; the position kept until a window opens again | `input_focus`, and the end of `input_keys` and `input_mouse` (the commands run out) |
| A window opened again begins as the first did | `input_focus` |
| The fields and the queries do not change during a tick | `input_keys`, `input_mouse` (each reads them in a system after the events) |
| The fields of `Mouse` and `Window.focused?` read in a GPU system | `input_gpu` (also with `MIDNIGHT_GPU=rows` and on a device in GPU mode) |
| The queries in an independent `each` that runs in pieces, with rows in three tables | `input_cores` (with `input_cores.split`) |
| A query gives a loop no reason to stay on one core; its argument is judged as any expression | `loops/cores_input` |
| A query with the wrong number or type of arguments, without its arguments, with a keyword argument | `fail/input_query_arguments` |
| `Mouse.inside`, `Window.focused`, an unknown member of `Keyboard` and of `Mouse`, `inside?` and `focused?` with parentheses | `fail/input_unknown_member` |
| `Keyboard` or `Mouse` used as a value | `fail/input_value` |
| Assigning to a field of `Mouse` or to `Window.focused?` | `fail/input_readonly` |
| A query in a GPU system, and in a function a GPU system calls | `fail/input_in_gpu` |
| Emitting a built-in event of the keyboard, the mouse or the focus | `fail/input_emit_builtin` |
| `key down`, `key up`, `key`, `mouse move`, `mouse down`, `mouse up`, `mouse B`, `mouse leave`, `scroll`, `blur`, `focus`, each answered as written | `input_keys`, `input_mouse`, `input_focus`, `input_events`, `examples/input` |
| Each command error, and their order when more than one applies: a name that is not a key or a button, a malformed or out-of-range number (too many places, a point with no digits, a `+`, an exponent, a missing number); a `key` command without the focus, after `blur` and after `close`; a key or button already down or up, also after a loss of focus; `mouse move` outside with no button held, also after a drag ends; `mouse down` or `mouse B` with the pointer not over the window, after `mouse leave` and after a `resize`; `mouse leave` twice; `blur` and `focus` twice | `drive_errors` |
| A driven window prints `input from commands` with `info`, headless and shown | `only_programs_with_a_window_read_the_window_variables`, `window_shown` |
| Keys, buttons, moves at multiples of 1/256 point at a scale of 1.5, the wheel, and a loss and a gain of focus from a real compositor reach a program as the commands do headless; `info` says `focused` and `pointer inside` | `window_input` (20 runs in each build mode) |
| A driven program takes no keyboard, mouse or focus from the desktop | `window_shown` (driven, inside a compositor whose seat has no devices) and criterion 8 of spec 0007, by hand; not covered by a test with input devices |
| `tests/window/input.c`: an absolute socket path only; refuses a compositor whose output is not headless; carries out every key and button and the wheel, and refuses a command it does not know | `input_client_needs_an_absolute_socket`, `input_client_refuses_a_desktop`, `input_client_takes_its_commands` |

## GPU systems

The rules a `gpu system` must follow are in "What a GPU block may contain"
and "What a GPU system may touch" of the reference. Each row is a
rule and the programs that break it. A rule applies inside a GPU block and
inside every function one calls; the `gpu_function_*` programs break rules
there, and their diagnostics carry a note that names the system and the call.
Programs that follow every rule are checked by the unit tests in
`src/check/tests/gpu.rs`.

| Rule | Files |
| --- | --- |
| The body is one or more `each` blocks | `fail/gpu_no_each` |
| The body is `each` blocks and nothing else | `fail/gpu_statement_outside_each` |
| No output | `fail/gpu_output_puts`, `fail/gpu_output_print`, `fail/gpu_function_puts` |
| No structural change: `spawn`, `despawn`, `add`, `remove` | `fail/gpu_spawn`, `fail/gpu_despawn`, `fail/gpu_add`, `fail/gpu_remove`, `fail/gpu_function_transitive` |
| No `emit`, no `on` | `fail/gpu_emit`, `fail/gpu_on` |
| No strings: literals, interpolation, `to_s`, operands of a comparison | `fail/gpu_string_literal`, `fail/gpu_string_interpolation`, `fail/gpu_to_s`, `fail/gpu_string_compare`, `fail/gpu_function_local_string` |
| No lists: literals, iteration | `fail/gpu_list_literal`, `fail/gpu_list_iteration` |
| Locals are numbers, `Bool`s, enums, entities and plain records: no record with a string or a list at any depth | `fail/gpu_struct_with_string`, `fail/gpu_struct_with_list_nested` |
| No `e[C]`, read or written | `fail/gpu_index_component`, `fail/gpu_index_component_write` |
| No `has?`, no `alive?` | `fail/gpu_has`, `fail/gpu_alive` |
| No `World.count`, with a query or without | `fail/gpu_world_count`, `fail/gpu_function_world_count` |
| No `World.tick`, `World.run`, `World.stop` | `fail/gpu_world_control` |
| No `srand`, `clock`, `sleep`, `exit` | `fail/gpu_srand`, `fail/gpu_clock`, `fail/gpu_sleep`, `fail/gpu_exit` |
| No `break` directly in a GPU block; `break` in a loop inside it is fine | `fail/gpu_break`, `fail/gpu_break_modifier` |
| No `return` anywhere in a GPU block | `fail/gpu_return`, `fail/gpu_return_in_nested` |
| Resources and `Time` are read-only | `fail/gpu_write_resource`, `fail/gpu_write_resource_field`, `fail/gpu_write_time_dt`, `fail/gpu_function_write_resource` |
| The parameters of the nested `each` are read-only | `fail/gpu_write_nested_param`, `fail/gpu_write_nested_param_whole` |
| `Entity` parameters are read-only | `fail/gpu_write_entity_param` |
| One nested `each`: not a second level, not a second one in the block | `fail/gpu_each_two_deep`, `fail/gpu_each_second` |
| The nested `each` is directly inside the block: not in a loop, not in a branch | `fail/gpu_each_in_loop`, `fail/gpu_each_in_branch` |
| A query term is plain: no string or list field | `fail/gpu_term_string_field`, `fail/gpu_term_list_field` |
| A query term has no `Float` or `Int` field, at any depth; the hint names the fields and the type to declare | `fail/gpu_term_float_field`, `fail/gpu_term_int_field`, `fail/gpu_term_struct_field` |
| A component with a `UInt32` field is a query term, of the outer and of the nested `each`; the field itself is not read or assigned through the parameter | `gpu_uint32_term`, `fail/gpu_uint32_read_term_field`, `fail/gpu_uint32_assign_term_field`; the unit test `a_component_with_a_uint32_field_is_a_term` in `src/check/tests/gpu.rs` |
| The terms of the nested `each` follow the same rules, also when only read | `fail/gpu_term_nested_each` |
| Types named in `with:` and `without:` are not restricted | `fail/gpu_term_filter_unrestricted` |
| Resource fields that are read are numbers, `Bool`s, enums, entities or plain structs | `fail/gpu_resource_string`, `fail/gpu_resource_list`, `fail/gpu_resource_struct_with_list` |
| Constants that are read are numbers, `Bool`s, enums, entities or plain structs | `fail/gpu_constant_string`, `fail/gpu_constant_list` |
| A `UInt32` field itself is not used in GPU code: no read of one (a resource field, a field of a struct in a resource field or in a constant, the result of a call, a receiver's field in a method), no assignment to one with `=` or `+=`, no constructor of a struct that has one among its own fields (also as a field default, also in a called function); the hint is to declare the field `Int32` | `fail/gpu_resource_uint32`, `fail/gpu_function_resource_uint32`, `fail/gpu_uint32_read_field`, `fail/gpu_uint32_read_term_field`, `fail/gpu_uint32_read_constant_field`, `fail/gpu_uint32_read_call_result`, `fail/gpu_function_uint32_read_field`, `fail/gpu_uint32_assign`, `fail/gpu_uint32_assign_term_field`, `fail/gpu_uint32_compound_assign`, `fail/gpu_uint32_construct`, `fail/gpu_uint32_construct_default`, `fail/gpu_function_uint32_construct` |
| A struct that has a `UInt32` field is a value in GPU code: read from a constant and a resource field, copied, passed, returned, compared, put inside another struct, its other fields read and assigned, its method called; the other fields of a resource that has a `UInt32` field are read; a function that uses one stays legal for ordinary callers | `gpu_uint32_carried`, `gpu_uint32_beside`, `fail/gpu_uint32_read_field`, `fail/gpu_uint32_assign`, `fail/gpu_uint32_construct_default`, `fail/gpu_function_uint32_construct`, `fail/gpu_function_uint32_read_field`; the unit test `a_struct_with_a_uint32_field_is_a_gpu_value` in `src/check/tests/gpu.rs` |
| A called function takes and returns numbers, `Bool`s, enums, entities and plain records | `fail/gpu_call_returns_string`, `fail/gpu_call_takes_list`, `fail/gpu_call_method_receiver`, `fail/gpu_function_bad_call` |
| A called function does not recurse: directly, through another function, through an operator, or further down the calls | `fail/gpu_recursion_direct`, `fail/gpu_recursion_mutual`, `fail/gpu_recursion_operator`, `fail/gpu_recursion_reached` |
| A called function contains no query | `fail/gpu_function_each`, `fail/gpu_function_world_count` |
| A function is reported on once, however many calls and systems reach it | `fail/gpu_function_puts` |
| An `Int` literal fits in 32 bits, in a block, in a called function and in a field default a constructor uses | `fail/gpu_int_literal_too_big`, `fail/gpu_int_literal_too_small`, `fail/gpu_function_int_literal`, `fail/gpu_int_literal_default` |
| An `Int` constant that GPU code reads fits in 32 bits: above, below, in a called function, in a field default a constructor uses; a constant made from one that does not fit is judged by its own value | `fail/gpu_constant_too_big`, `fail/gpu_constant_too_small`, `fail/gpu_function_constant_too_big`, `fail/gpu_constant_default_too_big`, `gpu_constant_divisors`; the unit test `a_known_constant_fits_in_32_bits_where_gpu_code_reads_it` in `src/check/tests/gpu.rs` |
| Independent errors in one block are all reported | `fail/gpu_several` |

### Strict GPU systems

The rules a `strict gpu system` adds. They apply inside its blocks and inside
every function it calls, and a function that both kinds of GPU system call is
checked for each. Strict systems that follow the rules are checked by the unit
tests in `src/check/tests/gpu.rs`.

| Rule | Files |
| --- | --- |
| `strict` goes only before `gpu system` | `fail/strict_system_not_gpu`; the unit test `strict_applies_to_gpu_systems_only` |
| No `Math.exp`, `Math.log` | `fail/strict_math_exp`, `fail/strict_math_log` |
| Exact `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2` allowed in strict and plain GPU systems | `strict_trig`, `gpu_trig_exact`; `src/emit/tests/gpu.rs` (`g32_trig_helpers_are_accurate`); `gpu_strict_trig` (`tests/device/strict_trig.c`) |
| No `**` with a `Float` result, except a square written `x ** 2.0` or `x ** 2` | `fail/strict_pow`; the unit tests `a_strict_system_may_square_and_take_roots`, `every_inexact_function_is_an_error_in_a_strict_system` |
| A function a strict system calls follows the same rules, even when a GPU system that is not strict calls it first; one that both call is reported on once for the rules of every GPU system | `fail/strict_function_math`; the unit tests `a_function_is_checked_for_each_kind_of_system_that_calls_it`, `an_error_in_a_function_both_kinds_of_system_call_is_reported_once` |

## What GPU systems compute

Programs with GPU systems that follow every rule. The suite runs them on the
C implementation of each block, and in its GPU mode on a device, so those
that print a `Float` a device may round differently state a tolerance in
their first line and print it rounded. Each expected output was
worked out by hand from "GPU systems" in the reference, except where
hand arithmetic does not reach: the orbits of `gpu_gravity`, the `Math`
results of `gpu_numbers`, and the random numbers of `gpu_rand`,
`gpu_control_flow` and `gpu_statements` were compared with separate C
programs written from the specification. The expected outputs of
`gpu_churn`, `gpu_stress`, `gpu_empty_queries` and `gpu_big_table` are the
CPU implementation's; what they claim is that a device prints the same
bytes after structural changes, and in `gpu_big_table` every row is checked
by the program itself.

| Behavior | Files |
| --- | --- |
| A block with no nested `each` updates its entities in place | `gpu_block_plain` |
| The gravity system of the specification | `gpu_gravity` |
| The nested `each` sees every entity as it was when the outer `each` began | `gpu_snapshot`, `gpu_tables`, `gpu_with_cpu_systems` |
| A run sees its own writes through the outer parameter and its old values through the nested one | `gpu_snapshot_own_row` |
| The nested `each` over more rows than a device runs per round of its loop, with `next` directly in its body and inside an `if` | `gpu_nested_rounds` |
| The outer and the nested query each match several tables | `gpu_tables` |
| Structural changes between ticks: spawns that grow tables and make new ones, despawns, adds and removes, on tables GPU blocks use | `gpu_churn`, `gpu_stress` |
| Queries that match no table, then some, then none again, outer and nested | `gpu_empty_queries` |
| A table beyond 4,194,240 rows, which a device runs as a dispatch in two dimensions | `gpu_big_table` |
| `with:` and `without:`, one type or a list, on both queries; a filter may name a component with a `String` | `gpu_filters` |
| `Entity` terms: `==`, `!=`, `Entity.none`, a handle stored in a component | `gpu_entity_term`, `gpu_index_from_cpu`, `gpu_field_types` |
| `next` in the block ends the run and keeps its writes; a field whose assignment was not reached keeps its value | `gpu_next_keeps_writes` |
| `break` and `next` in the nested `each`, which visits entities in the order an ordinary `each` does | `gpu_nested_break`, `gpu_entity_term` |
| `break` and `next` in a loop inside the block | `gpu_next_keeps_writes`, `gpu_control_flow` |
| The `each` blocks of one system run in order and see earlier writes | `gpu_two_blocks`, `gpu_nested_break`, `gpu_filters` |
| Fields read and written: `Float32`, `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `Bool`, enum, `Entity`, a struct whole and by field | `gpu_field_types`, `gpu_struct_methods` |
| A component a block only reads can be 1, 3 or 6 bytes; every position of a field within a word; a nested query over such components in two tables, whose snapshot is put together in CPU memory | `gpu_odd_row_size`, `gpu_churn` |
| Resource fields of every plain kind, known and unknown constants, struct constants | `gpu_uniforms`, `gpu_functions` |
| `Time.tick`, `Time.dt`, `Time.elapsed` | `gpu_uniforms`, `gpu_gravity` |
| Resources and `Time` are read when the `each` begins; a change between ticks is seen | `gpu_uniforms` |
| The largest and the smallest `Int` that fit in 32 bits come in whole from a resource field and from a constant; a `Float` is rounded | `gpu_uniforms` |
| An `Int` from outside that does not fit stops the program when the `each` begins: a resource field, a field of a struct in a resource field, a field of a struct constant; with no entity and no run that uses it | `panic/gpu_resource_int_too_big`, `panic/gpu_resource_int_too_small`, `panic/gpu_constant_int_too_big`, `panic/gpu_resource_int_too_big_unread`; the unit test `an_int_from_outside_is_checked_when_the_words_are_filled` in `src/emit/tests/gpu.rs` |
| A `UInt32` field beside a GPU block: the block reads the other fields of its resource and filters by a component that has one, and ordinary code reads and writes it between runs | `gpu_uint32_beside` |
| A struct with a `UInt32` field carried through a GPU block: values above the largest 32-bit `Int` come back unchanged and decide `==`, on the CPU and on a device | `gpu_uint32_carried` |
| A component with `UInt32` fields as a term: the fields the block does not name keep their values, a struct that holds one is copied from field to field and compared across a nested `each` and between components, and what ordinary code changes between runs is seen | `gpu_uint32_term`; the unit test `a_uint32_field_of_a_term_is_carried_as_its_bits` in `src/emit/tests/gpu.rs` |
| `Int` is 32 bits and wraps: `+`, `-`, `*`, unary minus, `abs`, `**` | `gpu_int_wrap`, `gpu_field_types` |
| An `Int` literal beyond 32 bits where a `Float` is expected is a `Float` literal, in a block and in a field default | `gpu_int_literal_as_float` |
| `Float` is 32 bits: literals out of range, products that overflow or vanish, 16777217 | `gpu_float_literals`, `gpu_functions` |
| `to_i`, `floor`, `ceil`, `round`: saturation, 0 for NaN, halves away from zero; `nan?` | `gpu_float_to_int` |
| `Int` `/` floors and `%` takes the divisor's sign, by a variable and by a constant; the smallest `Int` by -1 | `gpu_div_mod` |
| `/` and `%` by constants made by `/`, `%` and `**`: a constant is worked out at 64 bits and fits in 32 where the block reads it; the same operators between constants in the block work at 32 bits | `gpu_constant_divisors` |
| `Float` `%` takes the divisor's sign | `gpu_div_mod` |
| `abs`, `clamp`, `min`, `max`, `to_f`, `round(digits)`, the `Math` functions (exact 32-bit `sin`/`cos`/`tan`/`atan2` across all 49 `atan2` specials, subnormals, quadrant boundaries, top-5 cancellation floats and shared `def`), `**` on `Float` with either sign of base | `gpu_numbers`, `gpu_float_literals`, `gpu_trig_exact` |
| `**` on `Float`: a zero exponent, a zero base with an exponent of either sign, a negative base with a whole, a fractional and an infinite exponent, a base of 1 with an infinite and a NaN exponent, a base of -1 with an infinite exponent | `gpu_float_power` |
| `/` and `%` by a literal power of two: the quotient rounds toward negative infinity and the remainder takes the divisor's sign, for negative values and at the ends of the range | `gpu_power_of_two_divisors` |
| Release and debug builds give the same `Float` results for `**` and the `Math` functions, of fields and of constants, in a GPU system and in ordinary code; `x ** 2.0` is `x * x` | `float_modes_agree` |
| `%` on `Float` by zero is NaN | `gpu_float_power` |
| `%` on `Float` where rounding to 32 bits shows (`1000000.3125 % 0.1`), and beyond a quotient of 16,777,216 | not covered: the CPU and a GPU are allowed different results |
| `Math::PI` and `Math::E` | `gpu_replace_component` |
| A function computes at 32 bits when a GPU block calls it and at 64 bits otherwise | `gpu_functions`, `gpu_float_literals`, `gpu_int_wrap` |
| Functions that call functions, return early, loop, return nothing, return a struct | `gpu_functions`, `gpu_statements` |
| Struct construction, methods, operator methods, unary minus, `+=` through an operator, `==`, a struct with `Float` and `Int` fields | `gpu_struct_methods` |
| A whole component assigned through the parameter: from a constructor, with fields left to their defaults, from a function that takes and returns the component and reads `Time` | `gpu_replace_component` |
| A variable set from a helper call (`/`, `%`, `**`, `to_i`, `round`, a struct `==`), named alone as a statement, then used | `gpu_bare_variable` |
| `if`, `elsif`, `unless`, modifiers, `case` on `Int`, `Bool` and enum, the conditional operator, as statements and as values | `gpu_control_flow`, `gpu_statements`, `gpu_field_types` |
| `upto` to the largest 32-bit `Int` and `downto` to the smallest stop there, with `next` in the body | `gpu_count_to_the_end` |
| `while`, `until`, `loop`, `times`, `upto`, `downto` | `gpu_control_flow`, `gpu_next_keeps_writes`, `gpu_functions` |
| `&&` and `||` evaluate their right side only when it decides the result | `gpu_control_flow` |
| A division that the conditional operator, `&&` or `||` skips does not fail | `gpu_statements` |
| Operands are evaluated left to right, also when a later one assigns to a variable an earlier one read | `gpu_statements` |
| `rand` and `rand(n)`: the same in every run; different per entity, tick, draw and block; draws in called functions count | `gpu_rand`, `gpu_control_flow` |
| `srand` changes the numbers; drawing in a GPU system does not move the ordinary generator | `gpu_rand` |
| A call whose value is unused still draws | `gpu_statements` |
| `rand` follows the hash chain of the reference | `gpu_rand` (its numbers were compared with a separate C program) |
| A comparison with NaN, and a `Math` function outside its domain, on a GPU | not covered: the result is not specified |
| A block that does not fit the device runs on the CPU | `draw_unfit` (999 column buffers and its records make 1,000 storage buffers, more than any device binds; `gpu_programs` and `window_drawn` require the `info` line its `# on the CPU:` line states). Other limits are not covered: they need a device with small limits |
| `World.tick` returns when the GPU has finished the tick's work | not observable from a program's output; not covered |
| A GPU system between ordinary systems that read and write the same components, and top-level code between ticks | `gpu_with_cpu_systems`, `gpu_index_from_cpu` |
| On a device, the uploads and downloads `MIDNIGHT_GPU=stats` counts in a tick are the ones `midnight plan` lists; a column no ordinary code uses moves once | `gpu_transfers` |
| `e[C]` in ordinary code on a component a GPU block names, read, written and replaced | `gpu_index_from_cpu`, `gpu_entity_term`, `gpu_rows_poke` |
| The second block of a GPU system fails: nothing after it runs, not the next block, not the ordinary system after it | `panic/gpu_second_block_fails` |
| A GPU system of several blocks, one with a nested `each` over two tables and one that can fail, before an ordinary system that reads their results | `gpu_batch` |
| Rows moved in GPU memory, then written by `e[C]`, a spawn and a whole upload before the next GPU system: the writes land after the moves | `gpu_queue_order` |
| Despawning after CPU writes drop every data column off the GPU still updates the GPU's `Entity` column | `gpu_entities_despawn` |
| Despawning every row of an `ON_GPU` table and spawning a fresh row before a CPU read copies zero GPU rows cleanly | `gpu_fetch_empty_table` |
| Calling `exit` mid-tick after a drawing GPU system leaves the previous completed frame's draws intact | `draw_gpu_exit` |
| A block that uses none of its parameters | `gpu_statements` |
| Names that WGSL or C reserve, as fields, locals, parameters, functions and types | `gpu_names` |
| Run-time errors in a GPU system | `panic/gpu_*` (see [Runtime errors](#runtime-errors)) |

### What strict GPU systems compute

The expected outputs are the C implementation's, run with subnormals
flushed, and were checked by hand against IEEE single precision under the
rules of a strict GPU system. The bit helpers of strict code (comparisons,
`trunc`, `floor`, `ceil`, `to_f`) were compared with C's own operations on
every input. Every program holds on every device exactly, with no
tolerance.

| Rule | Files |
| --- | --- |
| `+`, `-`, `*` each rounded on their own: no fused `a * b + c` at cancellation, no fused product in `a * a + b * b`, no factored `a * b + b * c`; `x - x` and `x * 0.0` NaN for an infinity and a NaN; `-0.0 + 0.0` is `0.0`; `-x` and `x.abs` change only the sign; `x ** 2.0` is `x * x` | `strict_arithmetic` |
| `/` and `Math.sqrt` correctly rounded, with IEEE's special cases, divisors at and above 2^126, and quotients over the range | `strict_div_sqrt` |
| A subnormal operand is zero with its sign in arithmetic, comparisons and `floor`; a result below 2^-126 after rounding is zero with its sign; a product just below 2^-126 that rounds to it is 2^-126; a copy, `-x` and `x.abs` keep the bits; two literals with a subnormal product give `0.0` and `-0.0` | `strict_subnormals` |
| Comparisons with NaN, -0.0, subnormals and infinities; `min`, `max` and `clamp` | `strict_compare` |
| `to_f` of `Int`s above 2^24, ties to even; `to_i`, `floor`, `ceil`, `round` with subnormals, out of range and NaN; `%` and `round(digits)` | `strict_conversions` |
| A function called from a strict and from an ordinary GPU system means the strict thing in the first only | `strict_both_kinds` |
| Exact 32-bit `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2` (all 49 `atan2` specials, subnormals, quadrant boundaries, top-5 cancellation floats, shared `def`, no tolerance) | `strict_trig`, `gpu_trig_exact`; `src/emit/tests/gpu.rs` (`g32_trig_helpers_are_accurate`) |
| `rand` and `rand(n)` in a strict system | `strict_rand` |

### Strict GPU systems on a device

| Rule | Files |
| --- | --- |
| A strict GPU system gives the same results on every device and on the CPU, in both build modes | `gpu_programs` in GPU mode, over every `strict_*` program, as it is and with `rows` |
| A program whose GPU systems are all strict states no tolerance | `gpu_programs` |
| A device that passes the start-up check says so under `info` | `gpu_programs` |
| With `strict-cpu`, strict blocks run on the CPU with the same results and the other GPU systems on the device; `info` names the reason | `gpu_programs`, third run of every program with a strict system; `strict_both_kinds` has both kinds |
| A device that fails the start-up check runs strict blocks on the CPU | not covered: no device here fails it. `strict-cpu` takes the same path, and the unit tests of `src/emit/gpu/check.rs` show that each row of the check tells apart the rewrite it is there for |
| `/` and `Math.sqrt` of strict shaders are correctly rounded on the device: `sqrt` of every bit pattern, `/` of 2^28 pairs with edges and quotients next to a midpoint | `gpu_strict_div_sqrt` |
| Pure-`u32` `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2` of GPU shaders match CPU bits identically and stay within 0.53 ULP of 64-bit reference: all 2^32 bit patterns on hardware, stride-256 (2^24) on `llvmpipe` | `gpu_strict_trig` (`tests/device/strict_trig.c`) |

## Several cores

Three things are tested: where the compiler says a loop runs
(`tests/loops`, and the unit tests in `src/check/tests/effects.rs`), that a
program gives its expected output whatever the number of threads and
however the pieces are handed out, and that the loops meant to run in
pieces do.

### The guarantee

| Rule | Files |
| --- | --- |
| Output, exit status and runtime error do not depend on the number of threads | `thread_programs`: every program of `tests/run`, `examples` and `tests/panic` for which `midnight loops` prints a `gpu` or a `cores` line (123 programs), as a release and as a debug build, with `MIDNIGHT_THREADS` set to `1`, `4`, `3,small`, `7,small,reverse`, `64,small,jitter` and `2,small,awake`. A program that stops with an error must also print the same to standard output every time |
| A loop that can be split is split | `splits_match_expected`: the `NAME.split` files of `cores_gpu_tables`, `cores_gpu_rand`, `cores_queued`, `cores_emit`, `cores_sums`, `cores_reads`, `cores_function`, `cores_captures`, `input_cores`, `draw_cores`, `text_cores`, `image_cores`, `math_trig_exact` and `draw_angle`, against the lines `MIDNIGHT_THREADS=4,small,info` prints |
| Pieces of several rows, and pieces that cross from one table into the next | `cores_gpu_tables`, `cores_queued`, `cores_emit`, `cores_sums`, `cores_reads` and `draw_cores`, which are split with `MIDNIGHT_THREADS=4` and have rows in three or four tables of uneven size |
| No two threads touch the same memory unordered | `tsan_programs` and `tsan_pool_stress` with `MIDNIGHT_TEST_TSAN=1`; `checks.tsan` of the flake |
| With a device in use, the output and the `stats` counts are what they are without threads | in GPU mode, `gpu_programs`, `gpu_stats_match_plan` and `gpu_stats_match_expected` run again with `MIDNIGHT_THREADS=4,small`. `gpu_batch`, `gpu_overwrite_cpu`, `gpu_overwrite_gpu`, `gpu_queue_order`, `gpu_rare_assign`, `gpu_rows_add_remove`, `gpu_rows_despawn` and `gpu_transfers` have independent loops over components that GPU blocks name |
| An independent `each` over a component some GPU block names hands its terms to the runtime and calls nothing for the GPU copies itself | the unit test `an_independent_loop_lists_what_gpu_blocks_name` in `src/emit/tests/gpu.rs` |
| A program with no GPU system and no independent `each` does not read `MIDNIGHT_THREADS` | `only_programs_that_split_read_the_threads_variable` in `tests/suite.rs`, on `examples/hello.12am`. That such a program is built without `midnight_pool.c` is not covered by a test |

### GPU blocks on the CPU

| Rule | Files |
| --- | --- |
| A GPU block and a strict GPU block in pieces, with rows in three tables and a nested `each` that reads the snapshot of all of them | `cores_gpu_tables` |
| `rand` in a block that runs in pieces: the numbers depend on the entity, not on the thread | `cores_gpu_rand` |
| Two operations fail in different rows and pieces: the earliest in the source is reported | `panic/cores_gpu_two_failures` |
| Every other GPU program, in pieces | `thread_programs`, over every `gpu_*` and `strict_*` program and `examples/nbody` |

### Where a loop runs: `midnight loops`

Each row is a rule of an independent loop, or a reason `midnight loops`
prints, with the programs whose `.loops` file shows it and the unit test in
`src/check/tests/effects.rs` (`check::tests::effects`).

| Rule or reason | Files |
| --- | --- |
| One line for each `each` not written inside another, in source order, whatever it stands in: a system, a function, a method (`def Type.name`), a branch, a counting loop, an `on` block, the top level | `loops/where_loops_stand`, `loops/each_in_function`; `an_each_in_a_function_and_at_the_top_level_has_a_verdict` |
| `gpu` for each block of a GPU system, strict ones too; no line for a nested `each` | `loops/gpu_blocks`, `loops/swarm`; `a_gpu_block_is_gpu_and_an_each_inside_another_has_no_verdict` |
| The example of the reference | `loops/swarm` |
| Rule 1: ``uses a `String` `` (a literal, `to_s`, a string field, a constant, a variable of the code around the loop, a whole component with a string field, an `add` whose default is a string, an `emit` of an event with a string field, in a called function) | `loops/uses_string`; `rule_1_a_string_or_a_list_keeps_a_loop_on_one_core` |
| Rule 1: `uses a list` (an element read, a list variable indexed, pushed to and walked, a list built in the block, in a called function) | `loops/uses_list`; the same unit test |
| Rule 1: a term whose component has a string field that the block leaves alone is fine | `loops/cores_own_rows` (`level_up`); `rule_1_a_term_with_a_string_field_is_fine_when_the_block_leaves_it_alone`. A variable of the code around the loop that holds a string beside the number read: `cores_captures` (`below`) |
| Rule 2: ``assigns `e[C]` `` (whole, a field, a compound assignment, `…[C]` for a long entity expression, in a called function) | `loops/assigns_row`; `rule_2_assignments_outside_the_loops_own_rows` |
| Rule 2: ``assigns `C` through the nested `each` ``, in the block and in a called function | `loops/assigns_nested`, `loops/each_in_function` (`settle`); the same unit test |
| Rule 2: ``assigns `R.f` ``, ``assigns `Time.dt` ``, ``assigns `v` ``: a resource field, part of one, a compound assignment other than `+=` and `-=`, `Time.dt`, a variable of the code around the loop, a field of one, and in a called function | `loops/assigns_outside`, `loops/uses_list` (`stored`); the same unit test |
| Rule 2: ``assigns `R.f`; write `R.f += …` for a sum`` for an `Int` field or variable assigned itself plus or minus something; not for a `Float`, not for something else plus one | `loops/assigns_spelled_out`; `rule_2_an_int_assigned_itself_plus_something_gets_the_hint` |
| Rule 2: the loop's own parameters (a field, the whole component, an operator method) and variables created in the block can be assigned | `loops/cores_own_rows`, `loops/cores_sums` (`local_float`); `rule_2_variables_created_in_the_block_can_be_assigned` |
| Rule 3: ``reads `C`, which this loop assigns, by `e[C]` `` and ``… in the nested `each` ``, in the block and in a called function; reading one component and assigning another is fine | `loops/reads_assigned`; `rule_3_a_component_the_loop_assigns_is_not_read_another_way` |
| Rule 4: sums allowed: a resource field, two sums into one field, two fields, a variable of the code around the loop, in a branch, a counting loop and a nested `each`, with `+=` and `-=` | `loops/cores_sums`; `rule_4_whole_number_sums_are_collected_in_order` |
| Rule 4: `` `R.f += …` is a `Float` sum`` (a `Float` field, `-=`, a `Float32` field, a `Float` variable, in a called function) | `loops/float_sum`, `loops/swarm`; `rule_4_a_float_or_compact_sum_keeps_a_loop_on_one_core` |
| Rule 4: ``… is a sum into a compact field`` | `loops/compact_sum`; the same unit test |
| Rule 4: `` `R.f` is summed and also read`` (after the sum, before it, on the sum's own right-hand side, in a called function, a variable) | `loops/summed_and_read`; `rule_4_a_total_is_not_read_or_assigned_otherwise` |
| Rule 4: `` `R.f` is summed and also assigned`` (after, before, in a called function, a variable) | `loops/summed_and_assigned`; the same unit test |
| Rule 4: `` `R.f += …` is in a called function``, reached directly and through another function | `loops/sum_in_function`; `rule_4_a_sum_stands_in_the_block_itself` |
| Rule 5: `despawn` of the loop's own entity and of another, `add` of a tag and of a component with a value, `remove`, `emit`, and all of them in a called function | `loops/cores_queued`; `rule_5_queued_changes_and_events_are_fine` |
| Rule 5: a draw, directly, in a branch, in a counting loop, in a nested `each` and in a called function | `loops/cores_draws`; `rule_5_draws_are_fine` |
| Rule 6: `` `spawn` ``, `` `on` ``, `` `rand` `` (also `rand(n)`), `` `srand` `` (with a seed and without), `` `puts` ``, `` `print` ``, `` `clock` ``, `` `sleep` ``, `` `exit` ``, `` `World.stop` ``, each in the block and in a called function | `loops/does_spawn`, `loops/does_on`, `loops/does_rand`, `loops/does_srand`, `loops/does_puts`, `loops/does_print`, `loops/does_clock`, `loops/does_sleep`, `loops/does_exit`, `loops/does_world_stop`; `rule_6_each_deed_keeps_a_loop_on_one_core` |
| Rule 6: `` `World.tick` `` and `` `World.run` ``, held by a function | `loops/does_world_tick`, `loops/does_world_run`; `rule_6_tick_and_run_are_found_through_functions` |
| Rule 6: `` `Window.open` ``, held by a function | `loops/does_window_open` |
| Rule 6: `` `break` `` that leaves the `each`; one that leaves a loop inside the block is fine | `loops/does_break`; `rule_6_a_break_counts_only_when_it_leaves_the_each` |
| Rule 6: `` `return` `` in the block, in a loop inside it, in a nested `each`; one in a called function is fine | `loops/does_return`, `loops/swarm`; `rule_6_a_return_in_the_block_counts_and_one_in_a_called_function_does_not` |
| Rule 7: ``reads `C`, which the GPU system `name` uses, by `e[C]` `` and ``… in the nested `each` ``, in the block and in a called function; the loop's own parameter, and a nested `each` that never uses its parameter, are fine | `loops/reads_gpu`; `rule_7_a_component_of_a_gpu_block_is_reached_only_through_own_parameters` |
| What an independent loop may read: a constant, `Time`, a resource field, a variable and a parameter of the code around it, `e[C]`, `has?`, `alive?`, `World.count`, a nested `each`, one inside another; the queries of `Keyboard` and `Mouse`; exact trig, image quarter turns and rotated draws | `loops/cores_reads`, `loops/cores_input`, `loops/rotation_cores` |
| `next`, branches, loops, calls of functions, of methods and of functions that recurse | `loops/cores_control` |
| The first thing in source order is the reason | `loops/called_function` (`first_wins`, `in_order`), `loops/does_puts`, `loops/uses_list` (`stored`); `the_first_thing_in_source_order_is_the_reason` |
| A reason in a function names the function it is written in, its line, and the call in the block, through any number of calls, recursion, a method and an operator method | `loops/called_function`; `at_a_call_the_first_effect_of_the_function_is_the_reason` |
| An `each` in a function gets its verdict from its own block; a loop that calls a function whose loop only reads is independent, one whose loop assigns is not | `loops/each_in_function` |
| What the checker hands the emitter: query numbers, the summary of each function, the queries a loop can reach | `queries_are_numbered_through_functions_systems_and_the_top_level`, the `a_summary_…` tests, `a_call_stands_for_everything_its_function_does`, `an_operator_method_of_a_compound_assignment_is_a_call`, `functions_that_call_each_other_share_their_effects`, `an_independent_loop_lists_the_queries_it_can_reach` |

### What an independent loop does in pieces

| Rule | Files |
| --- | --- |
| Queued `despawn`, `add` and `remove`, on the loop's own entity and on others, are applied in the order of the rows: whose mark stays when several rows add one, which table and row an entity ends in, which handle the next `spawn` reuses | `cores_queued` (24,000 entities in four tables) |
| Events of two types are in the order of the rows; a second event of one type from one row follows the first; an `emit` in a called function | `cores_emit` (30,000 entities in three tables; the `on` blocks print the first events and a number that depends on the order of all) |
| Draws are in the order of the rows: a draw of the loop, of an `each` nested in it and of a function it calls | `draw_cores` (600 dots in three tables; `draws_match_expected` and every setting of `thread_programs` give its `.draws`) |
| Sums into resource fields and into variables, with `+=` and `-=`, several into one total, in a counting loop of the block and in a nested `each`, a total that wraps, a variable of the top level inside a counting loop | `cores_sums` (45,000 entities in three tables) |
| Reads of other entities: a nested `each`, `e[C]`, `has?`, `alive?`, `World.count`, a dead and a none handle skipped with `next` | `cores_reads` |
| A loop in a function: split when called from outside any `each`; part of a piece when called from an independent loop; where it stands when called from a loop on one core, where what it queues waits for that loop to end | `cores_function` |
| What a loop reads of the code around it: variables, the parameters of its function, `self` and the fields of a method's receiver, the variable of a counting loop, the parameter of an `on`, a constant, a resource field, a number out of a value that also holds a string | `cores_captures` |
| Loops that only assign their own rows, across the existing programs | `thread_programs`, over the `examples` (`bench` is only compiled), `gpu_*` and other programs with a `cores` line |

### Runtime errors on several cores

| Rule | Files |
| --- | --- |
| Two rows fail with different errors, the later row on the earlier line: the error of the earliest row, and the output printed before the loop | `panic/cores_two_failures` |
| Every row fails, each with a message of its own: the first row's | `panic/cores_every_row_fails` |
| A row fails and a later row, in another piece, never ends: the program still stops with the error, within ten seconds | `panic/cores_failure_before_endless` |
| A function the loop calls holds `World.tick`: the loop stays on one core, and the call is the runtime error it is on one thread | `panic/cores_tick_in_function`, `loops/does_world_tick` |
| An error in a function the loop calls, raised in the block of an `each` nested there | `panic/cores_failure_in_function` |

### Threads

| Rule | Files |
| --- | --- |
| The words of `MIDNIGHT_THREADS`: a number, `small`, `reverse`, `jitter`, `awake` | the settings of `thread_programs` |
| `info`: the thread count, and one line for each loop the first time it is split | `splits_match_expected` |
| An unknown word, and a number outside 1 to 256, is reported and ignored | `only_programs_that_split_read_the_threads_variable` |
| The pool on its own: a million loops of a few pieces one after another, loops after pauses, four threads for every processor, one processor (where the pool chooses one thread), started and stopped a thousand times, a loop in which pieces fail, one with a failing piece and a later piece that never ends, and one in which every thread is in the loop when two pieces fail; plain and with `reverse`, `jitter` and `awake` | `pool_stress`, and `tsan_pool_stress` with ThreadSanitizer, both over `tests/pool/stress.c` |
| One thread for each core the process may run on, on a machine with several | not covered: the tests give the count |

## Events

| Rule | Files |
| --- | --- |
| `emit` takes effect at once, inside `each` too | `event_emit_in_each`, `event_combat` |
| The events a loop on several cores emits are in the order one thread emits them in | `cores_emit` |
| `on` runs once per unseen event, oldest first; the parameter is a read-only copy | `event_each_on_once`, `event_types_independent`, `break_on`, `fail/readonly_on_param` |
| Every `on` keeps its own position | `event_each_on_once`, `break_on` |
| An `on` after the `emit` sees it in the same tick; one before it sees it in the next tick | `event_same_tick_next_tick` |
| Discarded at the end of the tick after the one it was emitted in | `event_discard`, `event_top_level` |
| Events emitted from top-level code count as emitted in the next tick | `event_top_level` |
| Events emitted while an `on` block runs are left for the next time that `on` runs | `event_emitted_during_on` |
| `break` skips the rest of the current batch | `event_break_next` (assumption 3) |
| `on` runs when control reaches it: at the top level, in functions | `event_top_level`, `event_each_on_once`, `fn_world_access` (assumption 4) |
| Event types are independent; events carry strings, lists, structs, enums, handles | `event_types_independent`, `event_combat`, `refcount` |
| `emit` / `on` with a non-event | `fail/emit_non_event`, `fail/on_non_event` |

## Built-ins

### Output

| Construct | Files |
| --- | --- |
| `puts a, b`; `puts` alone | `out_puts` |
| `print` | `out_print` |
| `puts`, `print`, `emit` take no command parentheses (grouped expressions after whitespace allowed) | `bare_calls_and_return_spawn`, `fail/command_parens` |
| `puts` of a string ending in a newline | `out_puts_trailing_newline` (assumption 8) |
| `to_s` of `Int` | `tos_int` |
| `to_s` of `Float`: `1.0`, `0.1`, `1e+20`, positional range | `tos_float`, `tos_float_range`, `types_basic` |
| `to_s` of `Infinity`, `-Infinity`, `NaN` | `tos_float_special`, `ops_float_special` |
| `to_s` of `Bool`, `String`, enum | `tos_bool_string_enum` |
| `to_s` of `Entity` | `entity_to_s` |
| `to_s` of struct, component, event | `tos_struct`, `struct_equality_to_s`, `out_puts_types` |
| `to_s` of lists, nested and empty | `tos_list` |
| A string inside a struct or list is quoted, with escapes | `tos_string_escapes`, `struct_equality_to_s` |

### Numbers

| Expression | Files |
| --- | --- |
| `n.abs`, `x.abs` | `num_abs`, `ops_unary_minus` |
| `n.to_f` | `num_conversions` |
| `x.to_i` | `num_conversions` |
| `x.floor`, `x.ceil`, `x.round`; `x.round` halves away from zero in ordinary code and GPU systems | `num_conversions`, `num_round_half` (assumption 11), `color_helpers`, `color_helpers_gpu` |
| `x.round(digits)`, halves away from zero | `num_round_digits`, `color_helpers`, `color_helpers_gpu` |
| `x.nan?` | `num_nan`, `ops_float_special` |
| `v.clamp(lo, hi)` for Int and Float | `num_clamp` |
| `min(a, b)`, `max(a, b)` | `num_min_max` |
| `Math.sqrt`, `sin`, `cos`, `tan`, `atan2`, `exp`, `log` | `math_functions`, `math_trig_exact` (`.split`: exact 64-bit `sin`/`cos`/`tan`/`atan2`, all 49 `atan2` specials, subnormals, Kahan's worst double, constants, split loop), `trig64_is_exact_across_modes` (`tests/runtime/trig64.c`: release, debug, software `NO_FMA`, hardware FMA) |
| `Math.lerp(a, b, t)` and `Math.lerp_angle(from, to, t)`: exact 64-bit, split loops, plain GPU and strict GPU 32-bit endpoints, `a == b` identity, monotonicity, shortest-arc `±π` wrapping, `NaN`/non-finite, constant expressions, and alias hints | `math_lerp`, `math_lerp_gpu`, `render_alpha`, `render_alpha_gpu`, `examples/drift`, `examples/flock`, `fail/math_lerp` |
| `Math::PI`, `Math::E` | `math_constants`, `const_expressions` |

### Strings

| Expression | Files |
| --- | --- |
| `s.length`, `s.bytesize` | `str_length_bytesize`, `str_escape_lengths` |
| `s.empty?` | `str_predicates` |
| `s.upcase`, `s.downcase` | `str_case` |
| `s.include?(t)`, `s.start_with?(t)`, `s.end_with?(t)` | `str_predicates` |
| `s.ljust(n)`, `s.rjust(n)` | `str_justify` |
| `s.ljust(n, pad)`, `s.rjust(n, pad)`: a pad of one character and of several, `n` below the length, characters beyond ASCII; an empty pad | `text_pad`, `panic/ljust_empty_pad`, `panic/rjust_empty_pad` |
| `s.to_i`, `s.to_f` | `str_to_number` |
| `s + t`, `s * n` | `str_concat_repeat`, `ops_string` |

### Lists

| Expression | Files |
| --- | --- |
| `xs.length`, `xs.empty?` | `list_basics` |
| `xs[i]` with positive and negative indexes | `list_basics` |
| `xs[i] = v` with positive and negative indexes | `list_index_write` |
| `xs.first`, `xs.last` | `list_basics` |
| `xs.push(v)` | `list_push_pop` |
| `xs.pop` | `list_push_pop` |
| `xs.delete_at(i)` | `list_delete_at`, `list_delete_at_negative` (assumption 12) |
| `xs.clear` | `list_clear` |
| `xs.include?(v)` | `list_include` |
| `xs + ys`, `xs * n` | `ops_list` |
| `xs.each`, `xs.each_with_index` | `loop_list_each`, `loop_each_with_index` |
| Element types of a literal; an Int among Floats | `lex_list_literals`, `conv_int_to_float`, `fail/type_list_elements` |
| `[]` takes its type from an annotation, a field, an argument, a declared return type | `lex_list_literals`, `vars_creation`, `fn_empty_list_return`, `fail/empty_list_no_type`, `fail/empty_list_no_type_method` |
| Mutation needs a list that is a place | `fail/push_readonly_list`, `fail/pop_readonly_list`, `fail/index_assign_readonly_param`, `fail/push_readonly_constant`, `fail/clear_readonly_constant`, `fail/delete_at_readonly_on_param`, `fail/push_readonly_iteration_param`, `fail/push_not_a_place` |
| Nested lists and lists of structs modified in place | `value_copy_lists`, `struct_fields_lists`, `loop_update_by_index`, `refcount` |

### Random numbers, time and exit

| Expression | Files |
| --- | --- |
| `rand` | `rand_properties` |
| `rand(n)` | `rand_properties`, `panic/rand_zero`, `panic/rand_negative` |
| `srand(seed)` | `rand_srand` |
| `srand` | `rand_srand` |
| `clock` | `clock_sleep` |
| `sleep(secs)` | `clock_sleep` |
| `exit`, `exit(code)` (status 0 only) | `exit_bare`, `exit_code_zero` |
| The generator starts from the same seed in every run | not covered: it needs two runs of one program |
| `exit` with a non-zero status | not covered: `tests/run` requires status 0 and `tests/panic` a runtime error message |

## Programs and files

| Rule | Files |
| --- | --- |
| Declarations visible before and after their definition, in every file | `fn_use_before_definition`, `system_order`, `require_declarations` |
| Top-level statements run once, in order | every program; `require_order` |
| Top-level variables are invisible in functions and systems | `fail/toplevel_variable_in_function`, `fail/toplevel_variable_in_system` |
| `require` loads a file relative to the requiring file | `require_declarations`, `require_order` (`lib/outer` requires `inner`) |
| `require` at the top level only; a file that can't be found | `fail/require_not_top_level`, `fail/require_not_found` |
| A file is loaded at most once | `require_order`, `require_systems` |
| Its top-level statements run at the point of the first `require` | `require_order` |
| Its systems are ordered where the `require` appears | `require_systems` |
| Strict paths for `require`, `Image` and `Sheet`: relative, `/`, ASCII printable, no `..`, no empty/`.` segments, no trailing `/`, exact case match, symlinks confined to the program's directory | `fail/require_paths`, `fail/image_paths`, `image_path_symlinks_and_cwd`, `src/path.rs` unit tests |

## What things cost

| Fact | Files |
| --- | --- |
| A component's fields are ordered to minimize padding; `Bool` and enum fields take one byte | `layout` (the size is asserted by a separate harness step) |
| A component a GPU block writes is rounded up to a multiple of 4 bytes; one that GPU blocks only read keeps its size | `gpu_odd_row_size`, `gpu_field_types` (the generated C asserts the size and every offset of each component a GPU block names); the unit tests `a_written_component_is_whole_words` and `a_read_only_column_can_have_rows_of_any_size` in `src/emit/tests/gpu.rs` |
| What a GPU system costs: the fixed cost of a block, the cost of a transfer, the copy a nested `each` reads | not observable from a program's output; `nix run .#bench-gpu` measures the first two |
| What moves, row by row, and how often the program waits for the GPU | see [What moves](#what-moves) |
| What several cores cost: the weight of a run | the unit tests `the_weight_of_a_run_counts_its_operations`, `the_weight_of_a_run_is_never_less_than_one`, `a_branch_weighs_its_condition_and_its_heaviest_arm`, `a_loop_that_is_not_a_query_weighs_eight_rounds`, `a_nested_each_weighs_its_block_times_its_rows_wherever_it_stands`, `a_call_weighs_what_its_function_weighs`, `factors_stop_at_the_limit`, `a_summary_has_the_weight_of_a_call` and `a_draw_weighs_its_arguments_and_8` in `src/check/tests/effects.rs`. The weight of a GPU block: the unit test `a_block_has_a_weight_and_runs_the_rows_it_is_given` in `src/emit/tests/gpu.rs` |
| What several cores cost: the size of a piece, the work from which a loop is split, the number of threads | `pieces_and_threads_follow_the_work` in `tests/suite.rs`, on the two loops of `cores_emit` with `MIDNIGHT_THREADS` set to `16,info`, `4,info` and `1,info`; `nix run .#bench-cores` measures the result. `cores_gpu_tables`, `cores_queued`, `cores_emit`, `cores_sums` and `cores_reads` have enough work to be split with `MIDNIGHT_THREADS=4`, into pieces of several rows that cross from one table into the next |
| A store of a value the compiler can bound within the field is not an operation that can fail: each rule, and the nearest case that does not fit | the unit test `a_store_whose_range_fits_is_not_checked` in `src/emit/tests/gpu.rs`; `gpu_narrow_ranges` (values at the ends of each range, no check left in the shader), `panic/gpu_store_clamp_too_wide`, `panic/gpu_store_mod_too_wide` |
| What a draw costs: 32 bytes a record, 64 for a tapered line or a triangle with a gradient (in ordinary code and GPU blocks); a light layer's targets and passes; the time of a frame | `gradient_records` (two slots a statement in GPU blocks, `draws` counting draws), `window_records_cap_keeps_continuations`, `light_stats`; `bench/draws.sh` measures the times |
| The other layout and cost facts (tables, 20 bytes per entity, tags take no space, costs of operations) | not observable from a program's output; not covered |

## Errors

| Rule | Files |
| --- | --- |
| Compile-time errors name the file, line and column and suggest a fix | every `tests/fail` program; the `*_suggest` files for suggestions |
| Several independent errors are all reported (including forbidden-parenthesis slips alongside type errors in one pass) | `fail/three_errors`, `fail/bare_calls_single_pass` |
| At most 20 errors are reported | `fail/error_cap` |
| `midnight tidy`: every rule (`def_parens`, `call_parens`, `command_parens`), idempotency, token-gluing boundaries, safety skips, `tidy && check` pipeline, multi-file `require`/symlinks/mtime, `--check`, and `--format json` | `tidy_fixes_every_rule_and_is_idempotent`, `tidy_token_gluing_boundaries`, `tidy_safety_skips_and_check_pipeline`, `tidy_multifile_require_symlinks_and_mtime`, `tidy_json_contract_and_errors` |
| Runtime errors print `FILE:LINE: runtime error: MESSAGE` and exit with status 1 | every `tests/panic` program |
| A loop on several cores stops with the error of the earliest failing row | `panic/cores_two_failures`, `panic/cores_every_row_fails`, `panic/cores_failure_before_endless`, `panic/cores_failure_in_function`; see [Several cores](#several-cores) |

## Grammar

Every production of the grammar is used by at least one `tests/run` program.
Syntax errors are in `fail/syntax_*`: `syntax_unexpected_token`,
`syntax_stray_end`, `syntax_unclosed_if`, `syntax_unclosed_def`,
`syntax_unclosed_do`, `syntax_unclosed_struct`, `syntax_unclosed_while`,
`syntax_unclosed_system`, `syntax_assignment_as_expression`,
`syntax_call_without_parentheses`, `syntax_keyword_as_variable`,
`syntax_gpu_reserved`, `syntax_strict_reserved`, `syntax_lowercase_type_name`,
`syntax_param_without_type`, `syntax_unless_elsif`,
`syntax_system_with_parameters`, `syntax_resource_method`,
`syntax_unterminated_string`, `syntax_variable_question_mark`.

## The two special tests

| Test | Covers |
| --- | --- |
| `refcount` | Strings and lists copied, modified and dropped through locals, struct fields, component fields, resource fields, events (read and discarded unread), queued commands (spawn and add inside `each`, also for entities despawned in the same batch), despawned entities, lists of strings, of lists and of structs with strings, arguments and return values, early `return` / `break` / `next` with live locals, replaced components (`add` of a present one, `e[C] = …`), removed components, reassigned variables, `pop` / `delete_at` / `clear` |
| `layout` | A component with a `Float`, a `Float32`, an `Int16`, a `UInt8`, a `Bool` and an enum field (`Body`, with the enum `Kind`), spawned, queried, modified and printed |

## What moves

The cost rules of "The transfer plan" and "What a GPU system costs". A
program's output does not depend on them; the `.stats` files count them on a
device, the same on every device, and `gpu_programs` runs every GPU program
again with `MIDNIGHT_GPU=rows`, where every row travels alone, against the
same expected output. The tables of the `gpu_rows_*` programs hold 200,000
rows of 8 bytes, enough for rows to travel alone.

| Rule | Files |
| --- | --- |
| A query term that is read: the array comes back, once per loop for every table and column, behind one wait | `gpu_batch`, `gpu_overwrite_gpu` (`nudge` reads five columns), `gpu_transfers` |
| A query term that can be assigned: uploaded later only after a tick in which an assignment ran, also when the loop is left by `break` or `return` | `gpu_rare_assign`, `gpu_transfers`; the unit test `a_loop_left_early_reports_what_it_wrote` in `src/emit/tests/gpu.rs` |
| An overwritten parameter, each rule and the nearest cases that are not: a field left out, a field read before the last is assigned, a read first, a compound assignment, an assignment in a branch, `break`, `return`, `e[C]` in a called function, a nested `each` that uses the component | `gpu_overwrite_cpu`, `gpu_overwrite_gpu`, `plan/overwrite_cpu`, `plan/overwrite_gpu`; the unit tests in `src/check/tests/overwrite.rs` |
| `e[C]`: a read brings one row back, a part written brings it back and sends it, a whole written only sends it; the same row read twice is one round trip | `gpu_rows_poke` |
| The charge: a fourth row read of a 1,600,000-byte column in one tick brings the column, three before it come alone; with `rows` all four come alone; small arrays always travel whole | `gpu_rows_poke` (`.stats`, `.rows.stats`), `gpu_rows_add_remove` (its tagged table) |
| `spawn` sends the new row with the next block, from an `each` and from the top level | `gpu_rows_spawn` |
| `despawn`: of the last row, of a row in the tail, of a row to send, of a row written in part, from an `each` and from the top level; a row only the GPU copy has is moved in GPU memory | `gpu_rows_despawn`, `gpu_queue_order` |
| `add` and `remove` bring back the rows they move; several queued in one `each` come back behind one wait; `add` of a component the entity has sends the row | `gpu_rows_add_remove` (`.stats`, `.rows.stats`) |
| A table that outgrows its buffer while only the GPU copy is current: the rows are copied to the new buffer in GPU memory | `gpu_rows_grow` |
| Consecutive blocks share one submission; a block that can fail waits; an ordinary system after a GPU system gets the work submitted without a wait | `gpu_batch`; the unit test `a_gpu_system_submits_before_an_ordinary_system` in `src/emit/tests/gpu.rs` |
| A write to a buffer that recorded work uses goes in after that work | `gpu_queue_order`, `gpu_rows_grow` |

## Transfer plans

What `midnight plan` prints. Each expected plan was worked out by hand from
the rule for where a column lives.

| Case | Files |
| --- | --- |
| Data that only GPU systems use stays on the GPU: an empty plan | `plan/stays_on_gpu` |
| Top-level code before the loop that ticks is not part of a tick | `plan/stays_on_gpu`, `plan/top_level` |
| Top-level code after the loop that ticks is not part of a tick | `plan/after_ticks` |
| A CPU system that reads what a GPU system writes: one download, no upload | `plan/reader` |
| A component a GPU system only reads is never downloaded | `plan/reader`, `plan/writer`, `plan/nested_each` |
| A CPU system that writes what a GPU system reads: an upload | `plan/writer`, `plan/nested_each` |
| A CPU system that writes what a GPU system writes: an upload and a download | `plan/writer`, `plan/functions` |
| A download comes from the last GPU system to write; consecutive GPU systems transfer nothing | `plan/writer`, `plan/nested_each` |
| A nested `each` over a component its block writes is no transfer | `plan/nested_each` |
| A component named only by a nested `each` has a GPU copy | `plan/nested_each` |
| What called functions do counts as the system's | `plan/functions` |
| `e[C]`, read, written in part and replaced: `rows` lines | `plan/entity_component`, `plan/functions`, `plan/top_level` |
| A strict GPU system is named `strict` and its name | `plan/strict` |
| A component a GPU block or an ordinary loop overwrites: no upload, no download | `plan/overwrite_gpu`, `plan/overwrite_cpu` |
| `World.count` and `has?` read no column | `plan/functions` |
| `spawn` sends the new rows of the table it spawns into, and no other table: `rows on spawn` | `plan/spawn`, the unit test `spawn_sends_the_new_rows_of_the_table_it_makes_and_no_other` in `src/plan/tests.rs` |
| `despawn` sends a row where both copies are current and moves it in GPU memory where only the GPU copy is: `rows on despawn` | `plan/despawn`, the unit test `despawn_sends_a_row_where_both_copies_are_current` in `src/plan/tests.rs` |
| `add` and `remove` bring back the row where only the GPU copy is current and send it: `rows on add`, `rows on remove` | `plan/add_remove` |
| A `rows` download leaves the GPU copy the only current one: a later reader still downloads | `plan/add_remove`, `plan/entity_component` |
| The plan shown in the reference | the test `the_reference_shows_the_plan_of_its_example` in `tests/suite.rs`; `plan/despawn` |
| `with:` and `without:` filters read no column | `plan/add_remove` (`freeze` filters on Heat, and its download is marked `rows on add`) |
| A term whose parameter the body never uses needs no column, in a GPU block or in ordinary code | `plan/untouched_terms` |
| Queries that `with:` and `without:` keep apart share no table and transfer nothing; tables that `add` makes count | `plan/filtered_tables` |
| The mark names the first structural change of a system that touches the component | the unit test `the_first_structural_change_of_a_system_is_named` in `src/plan/tests.rs` |
| Ticks written out one after another, with code between them, are not followed | the unit test `top_level_code_between_ticks_outside_a_loop_does_not_count` in `src/plan/tests.rs` |
| Components with no GPU copy never appear | `plan/despawn`, `plan/spawn` |
| Top-level code in the loop that ticks is the step `top level` | `plan/top_level` |
| Columns are lined up within a plan | `plan/despawn`, `plan/add_remove`, `plan/writer` |
| Render systems plan after simulation systems regardless of source order (`render NAME` / `strict render NAME`), and `gpu system` → `gpu render system` transfers nothing | `plan/render`, `examples/flock`, `loops/render`, `json/render_plan`, `json/render_loops` |

## Runtime errors

| Runtime error | Variant | File | Expected message |
| --- | --- | --- | --- |
| `e[C]`, entity alive but lacks `C` | read | `panic/component_missing_read` | `Entity(0v1) has no Health` |
| | field write | `panic/component_missing_write` | `Entity(0v1) has no Health` |
| | whole replace | `panic/component_missing_replace` | `Entity(0v1) has no Health` |
| | inside a function | `panic/component_missing_in_function` | `Entity(0v1) has no Health` |
| | after `remove` | `panic/component_removed_read` | `Entity(0v1) has no Health` |
| `e[C]`, entity dead | read | `panic/component_dead_read` | `Entity(0v1) is not alive` |
| | field write | `panic/component_dead_write` | `Entity(0v1) is not alive` |
| | whole replace | `panic/component_dead_replace` | `Entity(0v1) is not alive` |
| | old handle after the slot may have been reused | `panic/component_stale_handle` | `Entity(0v1) is not alive` |
| `e[C]` on `Entity.none` | read | `panic/component_none_read` | `Entity(none) is not alive` |
| | write | `panic/component_none_write` | `Entity(none) is not alive` |
| List index out of range | read | `panic/list_index_read` | `index 5 out of range for a list of length 3` |
| | read at the length | `panic/list_index_read_at_length` | `index 3 out of range for a list of length 3` |
| | write | `panic/list_index_write` | `index 5 out of range for a list of length 3` |
| | compound write | `panic/list_index_compound` | `index 3 out of range for a list of length 3` |
| | negative, read | `panic/list_index_negative_read` | `index -4 out of range for a list of length 3` |
| | negative, write | `panic/list_index_negative_write` | `index -4 out of range for a list of length 3` |
| | empty list | `panic/list_index_empty` | `index 0 out of range for a list of length 0` |
| | inner list | `panic/list_index_nested` | `index 1 out of range for a list of length 1` |
| | `delete_at` | `panic/list_delete_at` | `index 3 out of range for a list of length 3` |
| | `delete_at`, negative | `panic/list_delete_at_negative` | `index -4 out of range for a list of length 3` |
| `pop` / `first` / `last` on an empty list | `pop` | `panic/list_pop_empty` | `pop on an empty list` |
| | `first` | `panic/list_first_empty` | `first on an empty list` |
| | `last` | `panic/list_last_empty` | `last on an empty list` |
| Int `/` by zero | `/` | `panic/int_division_by_zero` | `division by zero` |
| | `/=` | `panic/int_division_assign_by_zero` | `division by zero` |
| | in a function | `panic/int_division_by_zero_in_function` | `division by zero` |
| Int `%` by zero | `%` | `panic/int_modulo_by_zero` | `modulo by zero` |
| | `%=` | `panic/int_modulo_assign_by_zero` | `modulo by zero` |
| Int does not fit a compact field or element | `Int8` above | `panic/compact_int8_overflow` | `128 does not fit in Int8` |
| | `Int8` below | `panic/compact_int8_underflow` | `-129 does not fit in Int8` |
| | `Int16` above, constructor argument | `panic/compact_int16_constructor` | `32768 does not fit in Int16` |
| | `Int16` below | `panic/compact_int16_underflow` | `-32769 does not fit in Int16` |
| | `Int16`, component given to `spawn` | `panic/compact_spawn_component` | `40000 does not fit in Int16` |
| | `Int32` above | `panic/compact_int32_overflow` | `2147483648 does not fit in Int32` |
| | `Int32` below | `panic/compact_int32_underflow` | `-2147483649 does not fit in Int32` |
| | `UInt8` above | `panic/compact_uint8_overflow` | `300 does not fit in UInt8` |
| | `UInt8` negative | `panic/compact_uint8_negative` | `-1 does not fit in UInt8` |
| | `UInt8`, compound assignment on `e[C]` | `panic/compact_uint8_compound` | `260 does not fit in UInt8` |
| | `UInt8`, through a query parameter | `panic/compact_uint8_query_param` | `-100 does not fit in UInt8` |
| | `UInt8`, resource field | `panic/compact_resource_field` | `256 does not fit in UInt8` |
| | `UInt8`, event field | `panic/compact_event_field` | `999 does not fit in UInt8` |
| | `UInt16`, keyword constructor argument | `panic/compact_uint16_constructor_keyword` | `65536 does not fit in UInt16` |
| | `UInt32` above | `panic/compact_uint32_overflow` | `4294967296 does not fit in UInt32` |
| | `UInt32` negative, compound assignment | `panic/compact_uint32_negative` | `-5 does not fit in UInt32` |
| | list element store | `panic/compact_list_element` | `256 does not fit in UInt8` |
| | list element compound store | `panic/compact_list_element_compound` | `260 does not fit in UInt8` |
| | `push` onto a `[Int8]` | `panic/compact_list_push` | `200 does not fit in Int8` |
| | `push` onto a `[UInt16]` component field | `panic/compact_list_field_push` | `70000 does not fit in UInt16` |
| | list literal with a computed element | `panic/compact_list_literal` | `300 does not fit in UInt8` |
| Int `**` with a negative exponent | variable | `panic/power_negative_exponent` | `negative exponent -2` |
| | computed | `panic/power_negative_exponent_computed` | `negative exponent -3` |
| `rand(n)` with `n <= 0` | zero | `panic/rand_zero` | `rand(0): the argument must be positive` |
| | zero from a list length | `panic/rand_empty_list_length` | `rand(0): the argument must be positive` |
| | negative | `panic/rand_negative` | `rand(-3): the argument must be positive` |
| `ljust` or `rjust` with an empty padding string | padding needed | `panic/ljust_empty_pad` | `` `ljust` needs a padding string that is not empty `` |
| | no padding needed | `panic/rjust_empty_pad` | `` `rjust` needs a padding string that is not empty `` |
| `World.tick` during a tick | in a system, under `World.tick` | `panic/world_tick_in_system` | `World.tick called while a tick is in progress` |
| | in a system, under `World.run` | `panic/world_tick_in_system_during_run` | `World.tick called while a tick is in progress` |
| | in a function called by a system | `panic/world_tick_in_function` | `World.tick called while a tick is in progress` |
| `World.run` during a tick | in a system, under `World.tick` | `panic/world_run_in_system` | `World.run called while a tick is in progress` |
| | in a system, under `World.run` | `panic/world_run_in_system_during_run` | `World.run called while a tick is in progress` |
| `World.tick` inside an `each` | in a function called from the body | `panic/world_tick_in_each` | `World.tick called inside an `each`` |
| `World.run` inside an `each` | in a function called from the body | `panic/world_run_in_each` | `World.run called inside an `each`` |
| `Window.open` during a tick | in a system | `panic/window_open_in_tick` | `Window.open called while a tick is in progress` |
| `Window.open` inside an `each` | in a function called from the body | `panic/window_open_in_each` | `Window.open called inside an `each`` |
| `Window.open` with a window open | | `panic/window_open_twice` | `Window.open called while a window is open` |
| `Window.open` with a size out of range | a width of 0 | `panic/window_open_too_narrow` | `Window.open: a width of 0 is less than 1` |
| | a height of 8193 | `panic/window_open_too_tall` | `Window.open: a height of 8193 is more than 8192` |
| Sheet index out of range | above the end | `panic/sheet_index_high` | `frame index 8 out of range for sheet WALK (8 frames)` |
| | below the negative bound | `panic/sheet_index_low` | `frame index -9 out of range for sheet WALK (8 frames)` |
| | from a top-level constant or variable | `panic/sheet_index_const` | `frame index 8 out of range for sheet WALK (8 frames)` |
| | argument order before draw | `panic/sheet_index_draw_order` | `frame index 8 out of range for sheet WALK (8 frames)` |
| | argument order before `angle:` evaluation | `panic/draw_image_angle_order` | `index 99 out of range for WALK, which has 8 frames` |
| | in a GPU block (unbounded) | `panic/sheet_index_gpu` | `frame index out of range` |
| | in a `gpu render system` triggered by lazy `draws` or explicit `render ALPHA` | `panic/render_gpu_error_draws`, `panic/render_gpu_error_render`, `render_post_exit_and_gpu_error_in_session` | `frame index out of range` |
| | in a loop on several cores (earliest row) | `panic/sheet_index_cores` | `frame index 8 out of range for sheet WALK (8 frames)` |
| No window can be shown | each reason the suite can reach | `a_window_that_cannot_be_shown_is_an_error` (suite) | `Window.open: no window can be shown: REASON; set MIDNIGHT_WINDOW=headless to run without one` |
| A failure in a GPU system (the message names no value) | `Int` `/` by zero | `panic/gpu_division_by_zero` | `division by zero` |
| | `Int` `%` by zero, in the nested `each` | `panic/gpu_modulo_by_zero` | `modulo by zero` |
| | `Int` `**` with a negative exponent | `panic/gpu_negative_exponent` | `negative exponent` |
| | `rand(n)` with `n <= 0` | `panic/gpu_rand_not_positive` | `rand: the argument must be positive` |
| | `UInt8` above, compound assignment | `panic/gpu_store_uint8` | `value does not fit in UInt8` |
| | `Int8` below | `panic/gpu_store_int8` | `value does not fit in Int8` |
| | `Int8`, a value clamped to one beyond the field | `panic/gpu_store_clamp_too_wide` | `value does not fit in Int8` |
| | `UInt8`, a value modulo one beyond the field | `panic/gpu_store_mod_too_wide` | `value does not fit in UInt8` |
| | `Int16` above, constructor argument | `panic/gpu_store_int16` | `value does not fit in Int16` |
| | `UInt16` negative, field of a struct in a component | `panic/gpu_store_uint16` | `value does not fit in UInt16` |
| | in a function the block calls: the line in the function | `panic/gpu_failure_in_function` | `modulo by zero` |
| | two operations fail in different runs: the earliest in the source is reported | `panic/gpu_earliest_failure` | `division by zero` |
| | in a tick after ticks that succeeded, in the nested `each`, in the second table, beyond the first 64 rows | `panic/gpu_late_failure` | `division by zero` |
| | operations fail in two files: the one in the file loaded first is reported | not covered | |
| | a failed operation gives 0 and the run goes on; a failed `rand(n)` draws no number | not observable: the program stops | |
| | nothing after the failing `each` runs | `panic/gpu_failure_stops_tick` | `negative exponent` |
| An `Int` from outside that does not fit, in a GPU system (reported when the `each` begins, on its line) | resource field, one above the largest, after a tick in which it fitted | `panic/gpu_resource_int_too_big` | `Budget.limit is 2147483648, which does not fit in the 32-bit Int of a GPU system` |
| | field of a struct in a resource field, one below the smallest; the block reads another field | `panic/gpu_resource_int_too_small` | `Board.grid.origin is -2147483649, which does not fit in the 32-bit Int of a GPU system` |
| | field of a struct constant | `panic/gpu_constant_int_too_big` | `LIMITS.high is 5000000000, which does not fit in the 32-bit Int of a GPU system` |
| | no entity matches, and the read is in a function behind a test | `panic/gpu_resource_int_too_big_unread` | `Budget.limit is 4294967296, which does not fit in the 32-bit Int of a GPU system` |
| A failure in a loop on several cores (the error of the earliest failing row) | two rows fail, the later row on the earlier line | `panic/cores_two_failures` | `division by zero` |
| | every row fails | `panic/cores_every_row_fails` | `Entity(0v1) has no Extra` |
| | a later row never ends | `panic/cores_failure_before_endless` | `modulo by zero` |
| | in a function the loop calls | `panic/cores_failure_in_function` | `Entity(19v1) has no Shield` |
| | `World.tick` through a function, in a loop that keeps every other rule | `panic/cores_tick_in_function` | `World.tick called inside an `each`` |
| | a GPU block in pieces, two failing operations in rows of different tables | `panic/cores_gpu_two_failures` | `division by zero` |

## Assumptions

Readings the tests rely on where the reference is ambiguous or silent. Each
is kept to the files named, so a disagreement stays local.

1. Entity numbering: indexes from 0, generations from 1, a freed slot reused
   by the next spawn with generation 2; a dead handle still prints its own
   index and generation. `entity_to_s`, and the messages of
   `panic/component_*`.
2. Entities with one component set, spawned in sequence with no removals,
   are visited in spawn order. `query_order_spawn` only.
3. `break` in `on` consumes the rest of the batch: the skipped events are
   not delivered to that `on` later. `event_break_next`.
4. A top-level `on` (or one in a function called from the top level) sees
   events emitted earlier from top-level code, with no tick run.
   `event_top_level`, `each_only_queries_defer`, `event_emit_in_each`,
   `break_on`, `modifier_break_next_emit`, `fn_world_access`.
5. A list literal of only Ints converts where a `[Float]` is expected.
   `conv_list_literal`.
6. Float `%` is floored like Int `%` (`-7.5 % 2.0` is `0.5`).
   `ops_float_modulo`.
7. Strings order bytewise (`"Zebra" < "apple"`). `ops_compare_strings`.
8. `puts "a\n"` writes two newlines. `out_puts_trailing_newline`.
9. `Int ** Int` wraps on overflow. `types_int_wrap_power`.
10. The smallest Int divided by -1 wraps, and its remainder is 0.
    `types_int_wrap_division`.
11. `round` sends halves away from zero, as "Numbers" states. `num_round_half`, `color_helpers`.
12. `delete_at` accepts a negative index. `list_delete_at_negative`.
13. Mixed Int and Float operands are accepted by `<`, `<=`, `>`, `>=`, and
    Int arguments by `clamp` on a Float and by `include?` on a `[Float]`.
    `ops_int_float_mixing`, `num_clamp`, `conv_list_elements`.
14. Quoted strings inside lists and structs escape `"`, `\`, newline and tab
    as `\"`, `\\`, `\n`, `\t`. Other characters are not tested.
    `tos_string_escapes`, `struct_equality_to_s`.
15. `to_s` and positional construction use the declaration order of fields,
    whatever order they are stored in. Every test that prints a struct;
    most directly `layout`.
16. A bare component name is accepted by `add` when every field has a
    default, and replaces a component that is present with its defaults.
    `entity_add_bare`.
17. A queued `add` carries the value its argument had when the `add` ran,
    and replaces a present component when the queue is applied, overwriting
    field writes made in between. `each_deferred_add_remove`.
18. Queued changes aimed at an entity that an earlier queued `despawn`
    killed do nothing. `each_deferred_order`, `refcount`.
19. `[]` takes its type from a declared return type, from the variable it is
    assigned to, and from a parameter. `fn_empty_list_return`,
    `vars_creation`, `lex_list_literals`.
20. A multi-line `case` can be written inside a call's parentheses.
    `case_expression_argument`.
21. A `case` over an enum that covers every variant is a value without an
    `else`. `case_enum_exhaustive`, `enum_case_value`.
22. Keyword arguments are evaluated in the order written.
    `eval_keyword_args`.
23. `return` inside list iteration, `loop do` and `while` leaves the
    enclosing function. `modifier_return`, `loop_loop`, `fn_early_return`,
    `refcount`.
24. Structural changes made outside a query, including inside list
    iteration, counting loops and `on`, are immediate.
    `each_only_queries_defer`.
25. `World.stop` called during a plain `World.tick` does not affect a later
    `World.run`. `world_run_stop`.
26. A system that changes `Time.dt` changes the amount added to
    `Time.elapsed` at the end of that same tick. `time_fields`.
27. A view parameter of `each` and `e[C]` for the same entity are the same
    storage: a write through one is read through the other at once.
    `each_field_writes_immediate`.
28. Constants are usable in a function defined above them, and a required
    file's constant after the `require` line. `const_scopes`,
    `require_declarations`.
29. A file reached as `lib/inner` from the root and as `inner` from
    `lib/outer` is one file. `require_order`.
30. `exit` with strings and lists still alive passes the debug build's
    check that buffers are freed. `exit_bare`, `exit_code_zero`.
31. Compound assignment works for every struct operator and for string and
    list `*=`. `struct_operators`, `ops_compound_assign`,
    `str_concat_repeat`.
32. `round(digits)` results print as the shortest text for the rounded
    value (`3.14`, `1234.6`). `num_round_digits`.
33. Inside an `each` with queued changes the tests never use `World.count`
    with no arguments or `each Entity`: the reference says a queued spawn is
    "alive" but that queries see the old world, and does not say which wins.

## Contradictions in the reference

1. `case` is a primary expression and so may appear inside parentheses,
   where newlines do not end statements, yet `case` needs newlines between
   its arms. `case_expression_argument`.
2. The prose says `==` can't be redefined; the grammar's `OPERATOR` does not
   include `==`, so `def ==` is a syntax error first.
   `fail/struct_redefines_equality` accepts either diagnostic.
3. Comparisons "do not chain", and the parser rejects `1 < x < 3` itself,
   although the grammar as written would parse it. `fail/comparison_chain`.

## Diagnostics

One row per `tests/fail` program. Each program states what must be reported,
and where, in its `# expect:` and `# at:` header lines; the exact text is not
in the reference, so each `.err` holds the compiler's output and is reviewed
against that header.

| Diagnostic | File | Line | Reference section |
| --- | --- | --- | --- |
| the component `Health` can't be listed bare in `add`: its field `hp` has no default | `add_bare_no_defaults.12am` | 10 | Entities |
| `add` takes components and tags; `Vec2` is a struct | `add_non_component.12am` | 10 | Entities |
| wrong number of arguments: `min` takes 2, found 1 | `args_builtin_count.12am` | 4 | Functions; Structs: Construction |
| wrong number of arguments: `Vec2` has 2 fields, found 3 values | `args_constructor_count.12am` | 9 | Functions; Structs: Construction |
| wrong number of arguments: `double` takes 1, found 2 | `args_function_count.12am` | 8 | Functions; Structs: Construction |
| wrong number of arguments: `greet` takes none, found 1 | `args_function_no_params.12am` | 8 | Functions; Structs: Construction |
| wrong number of arguments: `add` takes 2, found 1 | `args_function_too_few.12am` | 8 | Functions; Structs: Construction |
| wrong number of arguments: the method `scaled` of `Rect` takes 1, found 2 | `args_method_count.12am` | 14 | Functions; Structs: Construction |
| missing field `y` in the constructor of `Vec2` (it has no default) | `args_missing_field.12am` | 9 | Functions; Structs: Construction |
| missing field `y` in the constructor of `Vec2` (it has no default, so it can't be left off the end) | `args_missing_field_positional.12am` | 9 | Functions; Structs: Construction |
| a constructor call can't mix positional and keyword arguments | `args_mixed_positional_keyword.12am` | 9 | Functions; Structs: Construction |
| the keyword argument `x` is given twice | `args_repeated_keyword.12am` | 9 | Functions; Structs: Construction |
| unknown keyword argument `depth`: `Rect` has no field of that name | `args_unknown_keyword.12am` | 9 | Functions; Structs: Construction |
| type mismatch: `n` is an `Int`, but `n + 0.5` is a `Float` (a `Float` does not convert to `Int`) | `assign_compound_float_to_int.12am` | 5 | Types; Expressions |
| type mismatch: `x` is an `Int` (from its first assignment on line 4), found a `String` | `assign_different_type.12am` | 5 | Types; Expressions |
| type mismatch: `n` is an `Int` (from its first assignment on line 4), found a `Float` (a `Float` does not convert to `Int`) | `assign_float_to_int_variable.12am` | 5 | Types; Expressions |
| the block parameter `item` is named twice (the second reuses a name already in scope) | `block_param_duplicate.12am` | 5 | Variables and values; Programs and files |
| the block parameter `i` reuses the name of a variable that is already in scope (created on line 4) | `block_param_in_scope.12am` | 5 | Variables and values; Programs and files |
| the block parameter `i` reuses the name of the enclosing block's parameter (line 4) | `block_param_nested_reuse.12am` | 5 | Variables and values; Programs and files |
| the block parameter `pos` reuses the name of a variable that is already in scope (created on line 9) | `block_param_query_reuse.12am` | 11 | Variables and values; Programs and files |
| the block parameter `n` reuses the name of the function parameter `n` | `block_param_reuses_function_param.12am` | 5 | Variables and values; Programs and files |
| `break` outside a loop | `break_outside_loop.12am` | 5 | Control flow |
| `UInt8` is a built-in name (a compact type) and can't be redefined | `builtin_compact_type_redefined.12am` | 4 | Lexical structure: built-in names |
| `World` is a built-in name and can't be redefined (here, as a constant) | `builtin_name_redefined_constant.12am` | 4 | Lexical structure: built-in names |
| `Entity` is a built-in name and can't be redefined | `builtin_type_redefined.12am` | 4 | Lexical structure: built-in names |
| the `case` over the enum `Team` has no `else` and does not cover every variant; the missing one is named: `Green` | `case_enum_missing_one.12am` | 11 | Control flow: case |
| the `case` over the enum `Team` has no `else` and does not cover every variant; the missing ones are named: `Blue` and `Green` | `case_enum_missing_variants.12am` | 11 | Control flow: case |
| a `case` value must be an `Int`, a `String`, a `Bool` or an enum; found a `Float` | `case_value_float.12am` | 5 | Control flow: case |
| a `case` value must be an `Int`, a `String`, a `Bool` or an enum; found a `Vec2` | `case_value_struct.12am` | 10 | Control flow: case |
| `clear` needs a list that can be modified; `PRIMES` is a constant | `clear_readonly_constant.12am` | 6 | What can be modified; Lists |
| the constant 40000 does not fit in `Int16` (the field `level` of `Stats`; -32768 to 32767) | `compact_assign_int16_too_big.12am` | 9 | Compact field types |
| the constant 256 does not fit in `UInt8` (the field `hp` of `Stats`) | `compact_assign_too_big.12am` | 9 | Compact field types |
| the constant 300 (the value of `200 + 100`) does not fit in `UInt8` | `compact_constant_expression_too_big.12am` | 5 | Compact field types |
| the constant -129 does not fit in `Int8` (the field `offset` of `Tile`; -128 to 127) | `compact_constructor_keyword_too_small.12am` | 8 | Compact field types |
| the constant 300 does not fit in `UInt8` (the field `hp` of `Health`) | `compact_constructor_too_big.12am` | 8 | Compact field types |
| the constant -1 does not fit in `UInt8` (0 to 255) | `compact_default_negative_unsigned.12am` | 5 | Compact field types |
| the constant 300 does not fit in `UInt8` (0 to 255) | `compact_default_too_big.12am` | 5 | Compact field types |
| the compact type `Float32` can't be the type of a variable (only of fields and list elements); use `Float` | `compact_float32_variable.12am` | 4 | Compact field types |
| the constant 2147483648 does not fit in `Int32` (the field `offset` of `Record`) | `compact_int32_too_big.12am` | 8 | Compact field types |
| the constant 256 does not fit in `UInt8` (an element of a `[UInt8]`) | `compact_list_element_assign_too_big.12am` | 5 | Compact field types |
| the constant 256 does not fit in `UInt8` (an element of a `[UInt8]`) | `compact_list_literal_too_big.12am` | 4 | Compact field types |
| the constant 300 does not fit in `UInt8` (an element of a `[UInt8]`) | `compact_list_push_too_big.12am` | 5 | Compact field types |
| the constant 300 (the value of `BIG`) does not fit in `UInt8` (the field `hp` of `Health`) | `compact_named_constant_too_big.12am` | 10 | Compact field types |
| the compact type `Int16` can't be the type of a parameter (only of fields and list elements); use `Int` | `compact_parameter.12am` | 4 | Compact field types |
| the compact type `UInt8` can't be a return type (only the type of fields and list elements); use `Int` | `compact_return.12am` | 4 | Compact field types |
| the constant 65536 does not fit in `UInt16` (0 to 65535) | `compact_uint16_too_big.12am` | 5 | Compact field types |
| the constant -1 does not fit in `UInt32` (the field `id` of `Record`) | `compact_uint32_negative.12am` | 9 | Compact field types |
| the compact type `UInt8` can't be the type of a variable (only of fields and list elements); use `Int` | `compact_variable.12am` | 4 | Compact field types |
| type mismatch: `<` works on numbers and strings, not on `Bool` | `compare_bools.12am` | 6 | Expressions: Comparison |
| type mismatch: `<` works on numbers and strings, not on the enum `Team` | `compare_enums.12am` | 9 | Expressions: Comparison |
| type mismatch: `<` works on numbers and strings, not on `Vec2` | `compare_structs.12am` | 11 | Expressions: Comparison |
| comparison operators do not chain (`1 < x` is a `Bool`, which can't be compared with `3`); write `1 < x && x < 3` | `comparison_chain.12am` | 5 | Expressions: Comparison |
| the component `Marker` has no fields (a component has at least one); hint: declare it with `tag Marker` | `component_no_fields.12am` | 4 | Components and tags |
| the condition of `elsif` must be a `Bool`, found a `String` | `cond_elsif_not_bool.12am` | 8 | Types: No truthiness |
| the condition of `if` must be a `Bool`, found an `Int` | `cond_if_not_bool.12am` | 5 | Types: No truthiness |
| the condition of the `if` modifier must be a `Bool`, found an `Int` | `cond_modifier_not_bool.12am` | 5 | Types: No truthiness |
| the condition of the `unless` modifier must be a `Bool`, found an `Entity` | `cond_modifier_unless_not_bool.12am` | 5 | Types: No truthiness |
| the condition of `? :` must be a `Bool`, found an `Int` | `cond_ternary_not_bool.12am` | 5 | Types: No truthiness |
| the condition of `unless` must be a `Bool`, found a `String` | `cond_unless_not_bool.12am` | 5 | Types: No truthiness |
| the condition of `until` must be a `Bool`, found a `[Int]` | `cond_until_not_bool.12am` | 5 | Types: No truthiness |
| the condition of `while` must be a `Bool`, found an `Int` | `cond_while_not_bool.12am` | 5 | Types: No truthiness |
| the constant `LIMIT` is already defined (on line 4) and can't be changed | `const_assigned_twice.12am` | 5 | Constants; Structs: Defaults |
| a constant can be defined only by a top-level assignment, not inside a function | `const_in_function.12am` | 5 | Constants; Structs: Defaults |
| the value of the constant `START` is not a constant expression: `rand` can't be called in one | `const_not_constant_expression.12am` | 4 | Constants; Structs: Defaults |
| the constant `BASE` is used before its definition on line 5 (a constant may use only constants defined above it) | `const_uses_later_constant.12am` | 4 | Constants; Structs: Defaults |
| the value of the constant `AREA` is not a constant expression: it uses the variable `size` | `const_uses_variable.12am` | 5 | Constants; Structs: Defaults |
| a term of `World.count` must be a component or `Entity`; `Vec2` is a struct | `count_non_component.12am` | 9 | Queries |
| the tag `Frozen` can't be a term of `World.count`; hint: `World.count(Entity, with: Frozen)` | `count_tag_as_term.12am` | 6 | Queries |
| the default of the field `face` is not a constant expression: `rand` can't be called in one | `default_not_constant.12am` | 5 | Constants; Structs: Defaults |
| `delete_at` needs a list that can be modified; `batch` is the read-only parameter of `on` | `delete_at_readonly_on_param.12am` | 10 | What can be modified; Lists |
| `push` does not take a `do` block; `do … end` is accepted only by the loop forms (`times`, `upto`, `downto`, `each`, `each_with_index`, `loop`, a query `each`, `on`) | `do_block_not_loop.12am` | 5 | Control flow: blocks are not values |
| a function call can't take a `do` block (blocks are not values; `do … end` is accepted only by the loop forms) | `do_block_on_function.12am` | 8 | Control flow: blocks are not values |
| `Draw.image` and `Draw.rect` `angle:` and named-option form errors (named before positional, duplicate `angle:`, unknown option hints, wrong count with `angle:`, 6 positional args on `Draw.rect`, wrong `angle:` type) | `draw_angle_form.12am` | 9 to 25 | Drawing |
| `Draw.circle` takes 4 arguments, but 3 were given | `draw_arguments.12am` | 8 | Drawing |
| `Draw` is a built-in name and can't be redefined | `draw_as_value.12am` | 4 | Drawing |
| `Draw.circle` takes its color last | `draw_color_first.12am` | 6 | Drawing |
| a draw can't stand in a function called from a GPU system | `draw_gpu_places.12am` | 9 | Drawing; GPU systems |
| `Draw.image` form errors (named before positional, color first, path string, wrong argument order or count, 6 positional args with color fifth hinting `angle:`) | `draw_image_form.12am` | 10 to 23 | Drawing: Images |
| nothing opens a window for `Draw.image` to draw in | `draw_image_no_window.12am` | 7 | Drawing: Images |
| `Draw.image` argument type errors | `draw_image_types.12am` | 10 | Drawing: Images |
| `angle:` rejected with tailored hints on `Draw.circle`, `Draw.line`, `Draw.triangle` and `Draw.text` | `draw_no_angle.12am` | 8 to 11 | Drawing |
| `Draw.sprite` and other toolkit draw names (hinting at `Draw.image`) | `draw_not_shapes.12am` | 6 | Drawing; Drawing: Images |
| unknown type `Circle` (hinting at `Draw.circle`) | `draw_shape_names.12am` | 5 | Drawing |
| `Draw.text` takes no arguments by name | `draw_text_form.12am` | 7 | Drawing: Text |
| `Draw.text` can't stand in a function called from a GPU system | `draw_text_gpu.12am` | 9 | Drawing: Text; GPU systems |
| unknown function `text` (hinting at `Draw.text`) | `draw_text_hints.12am` | 5 | Drawing: Text |
| `Draw` has no `print` (hinting at `Draw.text`) | `draw_text_names.12am` | 6 | Drawing: Text |
| `Draw.text` own names and types | `draw_text_own_names.12am` | 15 | Drawing: Text |
| `Draw.text` takes a `String` to draw | `draw_text_types.12am` | 18 | Drawing: Text |
| nothing opens a window for `Draw.text` to draw in | `draw_text_without_window.12am` | 5 | Drawing: Text |
| `Draw` has no `rectangle` (hinting at `Draw.rect`) | `draw_unknown_member.12am` | 6 | Drawing |
| nothing opens a window for `Draw.circle` to draw in | `draw_without_window.12am` | 5 | Drawing |
| duplicate definition: the field `x` of `Vec2` is already defined on line 5 | `duplicate_field.12am` | 7 | Programs and files (one namespace); Functions |
| duplicate definition: the function `area` is already defined on line 4 (there is no overloading) | `duplicate_function.12am` | 8 | Programs and files (one namespace); Functions |
| duplicate definition: the method `doubled` of `Vec2` is already defined on line 7 | `duplicate_method.12am` | 11 | Programs and files (one namespace); Functions |
| duplicate definition: the parameter `a` of `add` is named twice | `duplicate_parameter.12am` | 4 | Programs and files (one namespace); Functions |
| duplicate definition: the system `move` has the name of the function defined on line 4 (systems and functions share a namespace) | `duplicate_system_function.12am` | 8 | Programs and files (one namespace); Functions |
| duplicate definition: the system `report` is already defined on line 4 | `duplicate_system.12am` | 8 | Programs and files (one namespace); Functions |
| duplicate definition: the type `Vec2` is already defined on line 4 | `duplicate_type.12am` | 8 | Programs and files (one namespace); Functions |
| duplicate definition: the type `Health` is already defined (as a component) on line 4 | `duplicate_type_kinds.12am` | 8 | Programs and files (one namespace); Functions |
| duplicate definition: the variant `Red` of `Team` is already defined on line 5 | `duplicate_variant.12am` | 7 | Programs and files (one namespace); Functions |
| `emit` takes an event; `Vec2` is a struct | `emit_non_event.12am` | 9 | Events |
| 25 independent errors: the first 20 are reported in source order, then a line saying that the rest were not shown | `error_cap.12am` | 4 to 23 | Errors |
| the element type of `[]` can't be inferred: nothing here supplies a type (annotate the variable, e.g. `xs: [Int] = []`) | `empty_list_no_type.12am` | 4 | Lists |
| the element type of `[]` can't be inferred: nothing here supplies a type | `empty_list_no_type_method.12am` | 4 | Lists |
| `add` is not allowed in a GPU system | `gpu_add.12am` | 12 | GPU systems |
| `alive?` is not allowed in a GPU system | `gpu_alive.12am` | 14 | GPU systems |
| `break` can't leave the `each` of a GPU system; the `break` inside the `while` is fine | `gpu_break.12am` | 15 | GPU systems |
| `break` can't leave the `each` of a GPU system, in the modifier form too | `gpu_break_modifier.12am` | 10 | GPU systems |
| can't call `Label.width` in a GPU system, because its receiver is a `Label`, whose field `text` is a `String` | `gpu_call_method_receiver.12am` | 21 | GPU systems |
| can't call `describe` in a GPU system, because it returns a `String`; the body of `describe` is not reported | `gpu_call_returns_string.12am` | 14 | GPU systems |
| can't call `total` in a GPU system, because its parameter `values` is a `[Float]`; the list argument is part of the same report | `gpu_call_takes_list.12am` | 18 | GPU systems |
| `clock` is not allowed in a GPU system | `gpu_clock.12am` | 10 | GPU systems |
| constant `BIG` is 5000000000, which does not fit in 32 bits, in a field default that a constructor in a GPU system uses | `gpu_constant_default_too_big.12am` | 11 | GPU systems |
| constant `STEPS` can't be read in a GPU system, because it is a `[Float]`: a list constant can't be iterated there | `gpu_constant_list.12am` | 12 | GPU systems |
| constant `TITLE` can't be read in a GPU system, because it is a `String` | `gpu_constant_string.12am` | 12 | GPU systems |
| constant `SPAN` is 4294967296, which does not fit in 32 bits; `QUARTER`, made from it, fits and is fine on line 14 | `gpu_constant_too_big.12am` | 15 | GPU systems |
| constant `BELOW` is -2147483649, which does not fit in 32 bits; `LOWEST`, -2147483648, is fine on line 13 | `gpu_constant_too_small.12am` | 14 | GPU systems |
| `despawn` is not allowed in a GPU system | `gpu_despawn.12am` | 10 | GPU systems |
| nested `each` inside a branch in a GPU system | `gpu_each_in_branch.12am` | 11 | GPU systems |
| nested `each` inside a loop in a GPU system | `gpu_each_in_loop.12am` | 11 | GPU systems |
| second nested `each` in a GPU block | `gpu_each_second.12am` | 18 | GPU systems |
| `each` nested two deep in a GPU system | `gpu_each_two_deep.12am` | 11 | GPU systems |
| `emit` is not allowed in a GPU system | `gpu_emit.12am` | 14 | GPU systems |
| `exit` is not allowed in a GPU system | `gpu_exit.12am` | 10 | GPU systems |
| can't call `name_of` in a function called from a GPU system, because it returns a `String` | `gpu_function_bad_call.12am` | 13 | GPU systems |
| constant `BIG` is 5000000000, which does not fit in 32 bits, in a function called from a GPU system; the ordinary call on line 20 is fine | `gpu_function_constant_too_big.12am` | 11 | GPU systems |
| `each` is not allowed in a function called from a GPU system, with a note naming the system and the call; the write through its parameter is not a second error | `gpu_function_each.12am` | 10 | GPU systems |
| 4294967296 does not fit in 32 bits, in a function called from a GPU system | `gpu_function_int_literal.12am` | 9 | GPU systems |
| `String` values are not allowed in a function called from a GPU system | `gpu_function_local_string.12am` | 9 | GPU systems |
| `puts` is not allowed in a function called from a GPU system, once, though two systems and three calls reach it | `gpu_function_puts.12am` | 9 | GPU systems |
| resource field `Config.mask` can't be read in a function called from a GPU system, because it is a `UInt32`; the ordinary call on line 22 is fine | `gpu_function_resource_uint32.12am` | 13 | GPU systems |
| `despawn` is not allowed in a function called from a GPU system, reached through another function and a method | `gpu_function_transitive.12am` | 18 | GPU systems |
| `Cell` can't be built in a function called from a GPU system, because its field `mask` is a `UInt32`; the ordinary call on line 24 is fine | `gpu_function_uint32_construct.12am` | 14 | GPU systems |
| field `mask` of `Cell` can't be read in a function called from a GPU system, for a method that reads its receiver's `UInt32` field by name; the method `older` on line 27 is fine, and so is the ordinary call on line 32 | `gpu_function_uint32_read_field.12am` | 13 | GPU systems |
| `World.count` is not allowed in a function called from a GPU system | `gpu_function_world_count.12am` | 9 | GPU systems |
| can't assign to `Stats.calls` in a function called from a GPU system | `gpu_function_write_resource.12am` | 13 | GPU systems |
| `has?` is not allowed in a GPU system | `gpu_has.12am` | 12 | GPU systems |
| `entity[Body]` is not allowed in a GPU system | `gpu_index_component.12am` | 14 | GPU systems |
| `entity[Body]` is not allowed in a GPU system, when it is assigned through too | `gpu_index_component_write.12am` | 14 | GPU systems |
| 4294967296 does not fit in 32 bits, for a field default that a constructor in a GPU system uses | `gpu_int_literal_default.12am` | 9 | GPU systems |
| 2147483648 does not fit in 32 bits; 2147483647 is fine | `gpu_int_literal_too_big.12am` | 11 | GPU systems |
| -2147483649 does not fit in 32 bits; -2147483648 is fine | `gpu_int_literal_too_small.12am` | 11 | GPU systems |
| `[Float]` values are not allowed in a GPU system: a list can't be iterated there | `gpu_list_iteration.12am` | 10 | GPU systems |
| `[Int]` values are not allowed in a GPU system; the later uses of `steps` are quiet | `gpu_list_literal.12am` | 10 | GPU systems |
| GPU system `idle` has no `each` | `gpu_no_each.12am` | 4 | GPU systems |
| `on` is not allowed in a GPU system | `gpu_on.12am` | 14 | GPU systems |
| `print` is not allowed in a GPU system; the interpolated string is part of the same report | `gpu_output_print.12am` | 10 | GPU systems |
| `puts` is not allowed in a GPU system | `gpu_output_puts.12am` | 10 | GPU systems |
| call to recursive function `factorial` in a GPU system: `factorial` calls itself | `gpu_recursion_direct.12am` | 15 | GPU systems |
| call to recursive function `even?` in a GPU system: `even?` calls `odd?`, which calls `even?` | `gpu_recursion_mutual.12am` | 21 | GPU systems |
| call to recursive function `Vec2.+` in a GPU system, when `+=` calls the operator: `Vec2.+` calls `Vec2.doubled`, which calls `Vec2.+` | `gpu_recursion_operator.12am` | 25 | GPU systems |
| call to `spread` in a GPU system reaches recursive function `fib`: `spread` calls `fib`, which calls itself | `gpu_recursion_reached.12am` | 19 | GPU systems |
| `remove` is not allowed in a GPU system | `gpu_remove.12am` | 12 | GPU systems |
| resource field `Config.steps` can't be read in a GPU system, because it is a `[Float]`, also when only an element is read | `gpu_resource_list.12am` | 14 | GPU systems |
| resource field `Config.title` can't be read in a GPU system, because it is a `String`; `Config.scale` is fine | `gpu_resource_string.12am` | 16 | GPU systems |
| resource field `Config.path` can't be read in a GPU system, because it is a `Path`, whose field `points` is a `[Float]` | `gpu_resource_struct_with_list.12am` | 19 | GPU systems |
| resource field `Config.mask` can't be read in a GPU system, because it is a `UInt32`; hint to declare it `Int32`; `Config.scale` is fine | `gpu_resource_uint32.12am` | 17 | GPU systems |
| `return` is not allowed in a GPU system | `gpu_return.12am` | 10 | GPU systems |
| `return` is not allowed in a GPU system, inside the nested `each` and inside a loop too | `gpu_return_in_nested.12am` | 11, 14 | GPU systems |
| four independent errors in one GPU block, in source order: `entity[Health]`, `puts`, the assignment to `Stats.total`, and `return` | `gpu_several.12am` | 18, 19, 20, 21 | GPU systems |
| `sleep` is not allowed in a GPU system | `gpu_sleep.12am` | 10 | GPU systems |
| `spawn` is not allowed in a GPU system | `gpu_spawn.12am` | 11 | GPU systems |
| `srand` is not allowed in a GPU system, with a seed and without | `gpu_srand.12am` | 10, 11 | GPU systems |
| statement outside `each` in a GPU system, once for each statement | `gpu_statement_outside_each.12am` | 9, 13 | GPU systems |
| `String` values are not allowed in a GPU system, once for each operand of `==` that makes one | `gpu_string_compare.12am` | 10 | GPU systems |
| `String` values are not allowed in a GPU system, once for the whole interpolated string | `gpu_string_interpolation.12am` | 10 | GPU systems |
| `String` values are not allowed in a GPU system; the later use of `name` is quiet | `gpu_string_literal.12am` | 10 | GPU systems |
| `Route` values are not allowed in a GPU system, because the field `path.points` is a `[Float]` | `gpu_struct_with_list_nested.12am` | 19 | GPU systems |
| `Label` values are not allowed in a GPU system, because the field `text` is a `String` | `gpu_struct_with_string.12am` | 15 | GPU systems |
| only the term `Position` is reported; `Named` and `Trail`, which hold a string and a list, are fine in `with:` and `without:` | `gpu_term_filter_unrestricted.12am` | 17 | GPU systems |
| `Position` can't be a term of an `each` in a GPU system, because its fields `x` and `y` are 64-bit `Float`s; hint to declare them `Float32` | `gpu_term_float_field.12am` | 11 | GPU systems |
| `Health` can't be a term of an `each` in a GPU system, because its field `hp` is a 64-bit `Int`; hint to declare it `Int32` | `gpu_term_int_field.12am` | 10 | GPU systems |
| `Trail` can't be a term of an `each` in a GPU system, because its field `points` is a `[Float32]` | `gpu_term_list_field.12am` | 10 | GPU systems |
| `Mass` can't be a term of an `each` in a GPU system, as a term of the nested `each` and when it is only read | `gpu_term_nested_each.12am` | 14 | GPU systems |
| `Named` can't be a term of an `each` in a GPU system, because its field `name` is a `String` | `gpu_term_string_field.12am` | 10 | GPU systems |
| `Motion` can't be a term of an `each` in a GPU system, because its fields `velocity.x` and `velocity.y`, inside a struct, are 64-bit `Float`s | `gpu_term_struct_field.12am` | 15 | GPU systems |
| `to_s` is not allowed in a GPU system | `gpu_to_s.12am` | 10 | GPU systems |
| can't assign to `cell.mask` in a GPU system, because it is a `UInt32`; the copy on line 19 and the assignment to `cell.age` on line 20 are fine | `gpu_uint32_assign.12am` | 21 | GPU systems |
| can't assign to `cell.stamp.serial` in a GPU system, for a `UInt32` field inside a struct field of a query parameter; the copy of the whole struct on line 16 is fine | `gpu_uint32_assign_term_field.12am` | 17 | GPU systems |
| can't assign to `grid.cell.mask` in a GPU system, once, for `+=` on a `UInt32` field inside a struct | `gpu_uint32_compound_assign.12am` | 25 | GPU systems |
| `Cell` can't be built in a GPU system, because its field `mask` is a `UInt32`; hint to declare it `Int32` | `gpu_uint32_construct.12am` | 15 | GPU systems |
| `Cell` can't be built in a GPU system, for a field default that a constructor there uses; `Grid` itself has no `UInt32` field, and `Grid(body.n, Config.cell)` on line 24 is fine | `gpu_uint32_construct_default.12am` | 15 | GPU systems |
| field `mask` of `Cell` can't be read in a GPU system, on the result of a call; the call itself, which takes and returns a `Cell`, is fine, and so is `.age` on line 24 | `gpu_uint32_read_call_result.12am` | 25 | GPU systems |
| field `mask` of `Cell` can't be read in a GPU system, inside a struct constant; the reads of `START.width` and `START.cell.age` on line 22 are fine | `gpu_uint32_read_constant_field.12am` | 23 | GPU systems |
| field `mask` of `Cell` can't be read in a GPU system, because it is a `UInt32`; the read of the other field `age` on line 19 is fine | `gpu_uint32_read_field.12am` | 20 | GPU systems |
| field `mask` of `Cell` can't be read in a GPU system, through a query parameter; `Cell` itself is fine as a term, and so is the assignment to `cell.age` on line 11 | `gpu_uint32_read_term_field.12am` | 12 | GPU systems |
| `World.stop`, `World.tick` and `World.run` are not allowed in a GPU system | `gpu_world_control.12am` | 10, 11, 12 | GPU systems |
| `World.count` is not allowed in a GPU system, with a query and without | `gpu_world_count.12am` | 10, 11 | GPU systems |
| can't assign to `e` and to `other` in a GPU system: `Entity` parameters are read-only there | `gpu_write_entity_param.12am` | 10, 12 | GPU systems |
| can't assign to `b.x` in a GPU system: `b` is a parameter of the nested `each` | `gpu_write_nested_param.12am` | 11 | GPU systems |
| can't assign to `b` in a GPU system: `b` is a parameter of the nested `each` | `gpu_write_nested_param_whole.12am` | 11 | GPU systems |
| can't assign to `Stats.total` in a GPU system: resources are read-only | `gpu_write_resource.12am` | 14 | GPU systems |
| can't assign to `Wind.force.x` in a GPU system: resources are read-only, their parts too | `gpu_write_resource_field.12am` | 19 | GPU systems |
| can't assign to `Time.dt` in a GPU system: `Time` is read-only | `gpu_write_time_dt.12am` | 10 | GPU systems |
| `has?` takes a component or tag; `Vec2` is a struct | `has_non_component.12am` | 10 | Entities |
| can't assign to an element of `xs`: a function parameter is read-only | `index_assign_readonly_param.12am` | 5 | What can be modified; Lists |
| type mismatch: `e[Health]` is a `Health`, found an `Armor` | `index_component_wrong_value.12am` | 13 | Entities |
| an entity is indexed by a component type; `Vec2` is a struct | `index_non_component.12am` | 10 | Entities |
| `Key`, `Mouse`, `Keyboard`, `KeyReleased`, `MouseButton` and `WindowUnfocused` are built-in names and can't be redefined | `input_builtin_names.12am` | 6, 9, 13, 16, 19, 23 | Lexical structure: built-in names; Keyboard and mouse |
| `KeyPressed`, `MousePressed` and `WindowFocused` are built-in events and can't be emitted | `input_emit_builtin.12am` | 7, 8, 9 | Keyboard and mouse: events |
| `Keyboard.down?` and `Mouse.pressed?` are not allowed in a GPU system, directly and in a function called from one, with the note naming the system and the call | `input_in_gpu.12am` | 17, 7 | Keyboard and mouse: where they can be read |
| a query without its argument, with two, with none in parentheses, with a keyword argument; a `MouseButton` for a `Key` and an `Int` for a `MouseButton` | `input_query_arguments.12am` | 7, 8, 9, 10, 11, 12 | Keyboard and mouse |
| can't assign to `Mouse.x`, `Mouse.wheel_y` (by `+=`), `Mouse.inside?` and `Window.focused?` | `input_readonly.12am` | 5, 6, 7, 8 | Keyboard and mouse; The window |
| unknown member `inside` for `Mouse` and `focused` for `Window`, suggesting the `?` spelling; `down` for `Keyboard`, suggesting `down?`; `wheel` for `Mouse`, with no suggestion; `Mouse.inside?` and `Window.focused?` take no arguments | `input_unknown_member.12am` | 7, 8, 9, 10, 11, 12 | Keyboard and mouse |
| `Keyboard` and `Mouse` are not values | `input_value.12am` | 4, 5 | Keyboard and mouse |
| type mismatch: the argument `xs` of `total` is a `[Float]`, found a `[Float32]` (the two list types do not convert to each other) | `list_float32_argument.12am` | 17 | Compact field types |
| type mismatch: `plain` is declared `[Float]`, found a `[Float32]` (the two list types do not convert to each other) | `list_float32_to_float.12am` | 9 | Compact field types |
| type mismatch: the field `heights` of `Mesh` is a `[Float32]`, found a `[Float]` (the two list types do not convert to each other) | `list_float_to_float32.12am` | 10 | Compact field types |
| type mismatch: `plain` is declared `[Int]`, found a `[UInt8]` (lists with different element storage are different types) | `list_uint8_to_int.12am` | 5 | Compact field types |
| `next` outside a loop | `next_outside_loop.12am` | 5 | Control flow |
| `on` takes an event type; `Position` is a component | `on_non_event.12am` | 9 | Events |
| `pop` needs a list that can be modified; `xs` is a function parameter and is read-only | `pop_readonly_list.12am` | 5 | What can be modified; Lists |
| `push` needs a list that is a place (a variable, a field, an element); the result of `numbers` is not one | `push_not_a_place.12am` | 8 | What can be modified; Lists |
| `push` needs a list that can be modified; `PRIMES` is a constant | `push_readonly_constant.12am` | 6 | What can be modified; Lists |
| `push` needs a list that can be modified; `row` is the read-only parameter of a list iteration | `push_readonly_iteration_param.12am` | 6 | What can be modified; Lists |
| `push` needs a list that can be modified; `xs` is a function parameter and is read-only | `push_readonly_list.12am` | 5 | What can be modified; Lists |
| `with:` takes components and tags; `Team` is an enum | `query_filter_non_component.12am` | 14 | Queries |
| a query term must be a component or `Entity`; `Vec2` is a struct | `query_non_component.12am` | 9 | Queries |
| syntax error: a query needs at least one term before its filters (use `Entity` to visit every entity) | `query_no_terms.12am` | 11 | Queries |
| the query has 2 terms but the block takes 1 parameter | `query_param_count.12am` | 14 | Queries |
| the query has 1 term but the block takes no parameters | `query_param_count_none.12am` | 9 | Queries |
| the query has 1 term but the block takes 2 parameters | `query_param_count_too_many.12am` | 9 | Queries |
| the type `Position` appears twice in the query (as a term and in `with:`) | `query_repeated_in_filter.12am` | 9 | Queries |
| the type `Position` appears twice in the query | `query_repeated_type.12am` | 9 | Queries |
| a query term must be a component or `Entity`; `Score` is a resource | `query_resource_term.12am` | 8 | Queries |
| the tag `Frozen` can't be a query term (a tag has no value to bind); hint: filter with `with: Frozen` | `query_tag_as_term.12am` | 11 | Queries |
| unknown query filter `withou`; the label names the two filters there are, `with:` and `without:` | `query_unknown_filter.12am` | 11 | Queries |
| the type `Frozen` appears twice in the query (in `with:` and in `without:`) | `query_with_and_without_same.12am` | 11 | Queries |
| can't assign to an element of `PRIMES`: a constant can't be changed | `readonly_constant_element.12am` | 6 | What can be modified; Lists |
| can't assign to `ORIGIN.x`: `ORIGIN` is a constant, and a part of a constant can't be changed | `readonly_constant_field.12am` | 11 | What can be modified; Lists |
| can't assign to `LIMIT`: a constant can't be changed | `readonly_constant.12am` | 6 | What can be modified; Lists |
| can't assign to `LIMIT`: a constant can't be changed | `readonly_constant_in_function.12am` | 7 | What can be modified; Lists |
| can't assign to `i`: the parameter of a counting loop is read-only | `readonly_counting_param.12am` | 5 | What can be modified; Lists |
| can't assign to `i`: the index parameter of `each_with_index` is read-only | `readonly_each_with_index_param.12am` | 6 | What can be modified; Lists |
| can't assign to `v.y`: `v` is a function parameter, and a part of a read-only value is read-only | `readonly_function_param_field.12am` | 10 | What can be modified; Lists |
| can't assign to `n`: a function parameter is read-only | `readonly_function_param.12am` | 5 | What can be modified; Lists |
| can't assign to `pt.x`: `pt` is the parameter of a list iteration, and a part of a read-only value is read-only | `readonly_list_iteration_param_field.12am` | 11 | What can be modified; Lists |
| can't assign to `x`: the parameter of a list iteration is read-only (to update elements, loop over indexes) | `readonly_list_iteration_param.12am` | 6 | What can be modified; Lists |
| can't assign to `k`: a method parameter is read-only | `readonly_method_param.12am` | 9 | What can be modified; Lists |
| can't assign to `hit.damage`: the parameter of `on` is a read-only copy | `readonly_on_param.12am` | 10 | What can be modified; Lists |
| can't assign to `hit`: the parameter of `on` is read-only | `readonly_on_param_whole.12am` | 10 | What can be modified; Lists |
| can't assign to `self.count`: `self` is read-only (methods cannot modify the receiver) | `readonly_self_dot_field.12am` | 8 | What can be modified; Lists |
| can't assign to the field `count` inside a method: methods cannot modify the receiver | `readonly_self_field.12am` | 8 | What can be modified; Lists |
| can't assign to `Time.elapsed`: it is read-only | `readonly_time_elapsed.12am` | 4 | What can be modified; Lists |
| can't assign to `Time.tick`: it is read-only | `readonly_time_tick.12am` | 4 | What can be modified; Lists |
| can't assign to `i`: the parameter of a counting loop is read-only | `readonly_upto_param.12am` | 5 | What can be modified; Lists |
| the recursive function `fact` needs a declared return type: its call to itself needs a type that is still being inferred | `recursion_direct_no_type.12am` | 6 | Functions |
| the recursive function `is_even` needs a declared return type: neither `is_even` nor `is_odd` declares one | `recursion_mutual_no_type.12am` | 11 | Functions |
| `remove` takes components and tags; `Vec2` is a struct | `remove_non_component.12am` | 10 | Entities |
| can't find the required file `no_such_helper_file.12am` (looked for next to this file) | `require_not_found.12am` | 4 | Programs and files |
| `require` is allowed at the top level only | `require_not_top_level.12am` | 7 | Programs and files |
| the resource `Score` is not a value type and can't be the type of a field | `resource_as_field_type.12am` | 9 | Resources |
| the resource `Score` as a whole is not a value; read its fields (`Score.points`) | `resource_as_value.12am` | 8 | Resources |
| the field `points` of the resource `Score` needs a default | `resource_field_no_default.12am` | 5 | Resources |
| unknown variable `square`: it was created inside the `do` block (line 5) and does not exist after it | `scope_after_do_block.12am` | 7 | Variables and values; Programs and files |
| unknown variable `label`: it was created inside the `if` (line 6) and does not exist after it; create it before the `if` | `scope_after_if.12am` | 8 | Variables and values; Programs and files |
| unknown variable `seen`: it was created inside the `while` body (line 6) and does not exist after the loop | `scope_after_while.12am` | 9 | Variables and values; Programs and files |
| unknown variable `i`: a block parameter does not exist after its block | `scope_block_param_after_block.12am` | 7 | Variables and values; Programs and files |
| `self` can be used only inside a method of a struct or component | `self_outside_method.12am` | 5 | Structs: Methods |
| the component `Position` can't be listed bare in `spawn`: its fields `x` and `y` have no defaults | `spawn_bare_no_defaults.12am` | 9 | Entities |
| the component `Health` can't be listed bare in `spawn`: its field `hp` has no default | `spawn_bare_partial_defaults.12am` | 9 | Entities |
| `spawn` takes components and tags; `Vec2` is a struct | `spawn_non_component.12am` | 9 | Entities |
| `spawn` lists the tag `Player` twice | `spawn_tag_twice.12am` | 6 | Entities |
| `spawn` lists the component `Position` twice | `spawn_type_twice.12am` | 9 | Entities |
| `Math.exp` cannot be used in a function called from a strict GPU system, though a GPU system that is not strict calls the same function first; a note names the call in `exact` | `strict_function_math.12am` | 9 | Strict GPU systems |
| `Math.exp` cannot be used in a strict GPU system | `strict_math_exp.12am` | 10 | Strict GPU systems |
| `Math.log` cannot be used in a strict GPU system | `strict_math_log.12am` | 10 | Strict GPU systems |
| `**` on `Float` cannot be used in a strict GPU system; a square is allowed, a cube is not | `strict_pow.12am` | 11 | Strict GPU systems |
| `strict` applies to a `gpu system` only | `strict_system_not_gpu.12am` | 8 | Strict GPU systems |
| the struct `Node` contains itself through the field `child` (allowed only through a list, `[Node]`) | `struct_contains_itself.12am` | 6 | Structs |
| the struct `Parent` contains itself through `Parent.child` and `Child.parent`; one diagnostic for the cycle | `struct_contains_itself_mutual.12am` | 5 | Structs |
| `==` is provided for every struct and can't be redefined (it is also not one of the operator names a method may have) | `struct_redefines_equality.12am` | 8 | Structs |
| `to_s` is provided for every struct and can't be redefined | `struct_redefines_to_s.12am` | 8 | Structs |
| syntax error: unexpected `=` inside an expression (assignment is a statement, not an expression) | `syntax_assignment_as_expression.12am` | 5 | Grammar; Lexical structure |
| syntax error: unexpected `4` after `double` (a call with arguments needs parentheses) | `syntax_call_without_parentheses.12am` | 8 | Grammar; Lexical structure |
| syntax error: `gpu` is a keyword (it goes before `system`) and can't name a variable | `syntax_gpu_reserved.12am` | 4 | Grammar; Lexical structure |
| syntax error: `tag` is a keyword and can't name a variable; a type name is expected after `tag`, found `=` | `syntax_keyword_as_variable.12am` | 4 | Grammar; Lexical structure |
| syntax error: a type name (beginning with an uppercase letter) is expected after `struct`, found `vec2` | `syntax_lowercase_type_name.12am` | 4 | Grammar; Lexical structure |
| syntax error: the parameter `n` needs a type (`n: Type`); found `)` where `:` is expected | `syntax_param_without_type.12am` | 4 | Grammar; Lexical structure |
| syntax error: unexpected `def` in a resource body (a resource holds fields only) | `syntax_resource_method.12am` | 7 | Grammar; Lexical structure |
| syntax error: unexpected `end`; no block is open | `syntax_stray_end.12am` | 6 | Grammar; Lexical structure |
| syntax error: `strict` is a keyword (it goes before `gpu system`) and can't name a variable | `syntax_strict_reserved.12am` | 4 | Grammar; Lexical structure |
| syntax error: unexpected `(` after the system name (a system has no parameters) | `syntax_system_with_parameters.12am` | 4 | Grammar; Lexical structure |
| the `def` block is never closed (an `end` is missing); the diagnostic points at the `def` that opened it, not at the end of the file | `syntax_unclosed_def.12am` | 4 | Grammar; Lexical structure |
| the `do` block is never closed (an `end` is missing); the diagnostic points at the `do` that opened it, not at the end of the file | `syntax_unclosed_do.12am` | 4 | Grammar; Lexical structure |
| the `if` block is never closed (an `end` is missing); the diagnostic points at the `if` that opened it, not at the end of the file | `syntax_unclosed_if.12am` | 5 | Grammar; Lexical structure |
| the `struct` block is never closed (an `end` is missing); the diagnostic points at the `struct` that opened it, not at the end of the file | `syntax_unclosed_struct.12am` | 4 | Grammar; Lexical structure |
| the `system` block is never closed (an `end` is missing); the diagnostic points at the `system` that opened it, not at the end of the file | `syntax_unclosed_system.12am` | 4 | Grammar; Lexical structure |
| the `while` block is never closed (an `end` is missing); the diagnostic points at the `while` that opened it, not at the end of the file | `syntax_unclosed_while.12am` | 5 | Grammar; Lexical structure |
| syntax error: unexpected `)` where an expression is expected | `syntax_unexpected_token.12am` | 5 | Grammar; Lexical structure |
| syntax error: unexpected `elsif` (an `unless` takes only an optional `else`) | `syntax_unless_elsif.12am` | 8 | Grammar; Lexical structure |
| unterminated string literal; the diagnostic points at the opening quote | `syntax_unterminated_string.12am` | 4 | Grammar; Lexical structure |
| a variable name can't end in `?` (only function and method names may) | `syntax_variable_question_mark.12am` | 4 | Grammar; Lexical structure |
| `move` is a system; systems are not called by name (they run on `World.tick`) | `system_called.12am` | 8 | Systems and ticks |
| `move` is a system; systems are not called by name (they run on `World.tick`) | `system_called_with_parens.12am` | 8 | Systems and ticks |
| the tag `Frozen` is not a value type and can't be the type of a field | `tag_as_field_type.12am` | 7 | Components and tags |
| the tag `Frozen` has no value and can't be constructed; write the bare name `Frozen` | `tag_constructed.12am` | 6 | Components and tags |
| the tag `Frozen` has no value and can't be read from an entity; use `e.has?(Frozen)` | `tag_indexed.12am` | 7 | Components and tags |
| the tag `Frozen` has no value and can't be stored in a variable | `tag_in_variable.12am` | 6 | Components and tags |
| three independent errors, ALL reported in one run, in source order: | `three_errors.12am` | 9, 13, 17 | Errors |
| unknown variable `total` inside the function `show`: top-level variables are not visible in functions (state belongs in a resource or on an entity) | `toplevel_variable_in_function.12am` | 7 | Variables and values; Programs and files |
| unknown variable `speed` inside the system `move`: top-level variables are not visible in systems (state belongs in a resource or on an entity) | `toplevel_variable_in_system.12am` | 7 | Variables and values; Programs and files |
| type mismatch: `count` is declared `Int`, found a `Float` (a `Float` does not convert to `Int`) | `type_annotation.12am` | 4 | Types; Expressions |
| type mismatch: the field `y` of `Vec2` is a `Float`, found a `String` | `type_argument_constructor.12am` | 9 | Types; Expressions |
| type mismatch: the argument `n` of `double` is an `Int`, found a `Float` (a `Float` does not convert to `Int`; use `to_i`, `floor`, `ceil` or `round`) | `type_argument_float_to_int.12am` | 8 | Types; Expressions |
| type mismatch: the argument `n` of `double` is an `Int`, found a `String` | `type_argument.12am` | 8 | Types; Expressions |
| type mismatch: a `case` used as a value needs branches of one type; found a `String` and an `Int` | `type_case_branches.12am` | 7 | Types; Expressions |
| type mismatch: the `case` value is an `Int`, but this `when` candidate is a `String` | `type_case_when.12am` | 7 | Types; Expressions |
| type mismatch: `==` can't compare an `Int` with a `String` | `type_equality_different_types.12am` | 5 | Types; Expressions |
| type mismatch: the field `hp` of `Health` is an `Int`, found a `String` | `type_field_assign_component.12am` | 9 | Types; Expressions |
| type mismatch: the field `x` of `Vec2` is a `Float`, found a `String` | `type_field_assign.12am` | 10 | Types; Expressions |
| type mismatch: the default of the field `hp` must be an `Int`, found a `String` | `type_field_default.12am` | 5 | Types; Expressions |
| type mismatch: an `if` used as a value needs branches of one type; found a `String` and an `Int` | `type_if_branches.12am` | 5 | Types; Expressions |
| type mismatch: a list index must be an `Int`, found a `String` | `type_index_not_int.12am` | 5 | Types; Expressions |
| type mismatch: an element of a `[Int]` is an `Int`, found a `String` | `type_list_element_assign.12am` | 5 | Types; Expressions |
| type mismatch: the elements of a list literal share one type; the first is an `Int`, this one is a `String` | `type_list_elements.12am` | 4 | Types; Expressions |
| type mismatch: `push` on a `[Int]` takes an `Int`, found a `String` | `type_list_push.12am` | 5 | Types; Expressions |
| type mismatch: `+` can't be applied to an `Int` and a `String` | `type_operands.12am` | 4 | Types; Expressions |
| type mismatch: `+` can't join a `[Int]` and a `[String]` | `type_operands_list_concat.12am` | 6 | Types; Expressions |
| type mismatch: the operands of `&&` must be `Bool`, found an `Int` | `type_operands_logical.12am` | 6 | Types; Expressions |
| type mismatch: unary `-` can't be applied to a `String` | `type_operands_negate_string.12am` | 5 | Types; Expressions |
| type mismatch: `!` needs a `Bool`, found an `Int` | `type_operands_not.12am` | 5 | Types; Expressions |
| type mismatch: the right operand of `+` on `Vec2` (parameter `other`) is a `Vec2`, found an `Int` | `type_operands_operator_method_argument.12am` | 14 | Types; Expressions |
| type mismatch: `*` on a `String` needs an `Int` count, found a `String` | `type_operands_repeat_count.12am` | 4 | Types; Expressions |
| `+` is not defined for `Vec2` (the struct has no method named `+`) | `type_operands_struct_no_operator.12am` | 11 | Types; Expressions |
| type mismatch: `*` can't be applied to an `Int` and a `Vec2` (an operator method applies only when the struct is the left operand) | `type_operands_struct_on_right.12am` | 14 | Types; Expressions |
| type mismatch: `Score.points` is an `Int`, found a `Float` (a `Float` does not convert to `Int`) | `type_resource_field_assign.12am` | 8 | Types; Expressions |
| type mismatch: `name_of` returns `String`, but its last expression is an `Int` | `type_return.12am` | 5 | Types; Expressions |
| the return type of `pick` can't be inferred: it returns a `String` on line 5 and an `Int` on line 6 | `type_return_inconsistent.12am` | 6 | Types; Expressions |
| `answer` declares the return type `Int`, but its body can end without a value | `type_return_missing_value.12am` | 4 | Types; Expressions |
| type mismatch: `label` returns `String`, but `return` is given an `Int` | `type_return_statement.12am` | 5 | Types; Expressions |
| type mismatch: the branches of `? :` are an `Int` and a `String` | `type_ternary_branches.12am` | 5 | Types; Expressions |
| unknown component `Postion`, suggesting `Position` | `unknown_component_query_suggest.12am` | 14 | Errors (suggestions); the section of the thing named |
| unknown constant (or type) `GRAVTY`, suggesting `GRAVITY` | `unknown_constant_suggest.12am` | 6 | Errors (suggestions); the section of the thing named |
| unknown variant `Purple` of the enum `Team`, with no suggestion | `unknown_enum_variant.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown variant `Gren` of the enum `Team`, suggesting `Green` | `unknown_enum_variant_suggest.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown field `heigt` on `Rect`, suggesting `height` | `unknown_field_assign_suggest.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown field (or method) `opacity` on `Rect`, with no suggestion | `unknown_field.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown field (or method) `depth` on `Position`, with no suggestion | `unknown_field_query_param.12am` | 11 | Errors (suggestions); the section of the thing named |
| unknown field (or method) `widt` on `Rect`, suggesting `width` | `unknown_field_suggest.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown function `frobnicate`, with no suggestion | `unknown_function.12am` | 8 | Errors (suggestions); the section of the thing named |
| unknown function `total`: `total(…)` is always a function call, and `total` is only a local variable | `unknown_function_local_variable.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown function `doubl`, suggesting `double` | `unknown_function_suggest.12am` | 8 | Errors (suggestions); the section of the thing named |
| unknown constant `Math::TAU`, with no suggestion (`Math` has `PI` and `E`) | `unknown_math_constant.12am` | 4 | Errors (suggestions); the section of the thing named |
| unknown function `Math.sqr`, suggesting `sqrt` | `unknown_math_function_suggest.12am` | 4 | Errors (suggestions); the section of the thing named |
| unknown method `frobnicate` on a list (`[Int]`), with no suggestion | `unknown_method_builtin.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown method `explode` on `Rect`, with no suggestion | `unknown_method.12am` | 14 | Errors (suggestions); the section of the thing named |
| unknown method `lengh` on a list (`[Int]`), suggesting `length` | `unknown_method_list_suggest.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown method `upcas` on `String`, suggesting `upcase` | `unknown_method_string_suggest.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown method `scale` on `Rect`, suggesting `scaled` | `unknown_method_suggest.12am` | 14 | Errors (suggestions); the section of the thing named |
| unknown method `upcase` on `Int` (it exists on `String` only) | `unknown_method_wrong_type.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown method `new` on the type `Entity`, whose one operation is `Entity.none` | `unknown_method_entity_type.12am` | 4 | Errors (suggestions); Entities |
| unknown field `point` on the resource `Score`, suggesting `points` | `unknown_resource_field_suggest.12am` | 9 | Errors (suggestions); the section of the thing named |
| unknown component or tag `Playr` in `with:`, suggesting `Player` | `unknown_tag_filter_suggest.12am` | 11 | Errors (suggestions); the section of the thing named |
| unknown field `elapse` on `Time`, suggesting `elapsed` | `unknown_time_field_suggest.12am` | 4 | Errors (suggestions); the section of the thing named |
| unknown type `Flot`, suggesting the built-in `Float` | `unknown_type_builtin_suggest.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown type `Vec3`, suggesting `Vec2` | `unknown_type_constructor_suggest.12am` | 9 | Errors (suggestions); the section of the thing named |
| unknown type `Polygon`, with no suggestion | `unknown_type.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown type `Quaternion`, with no suggestion | `unknown_type_parameter.12am` | 4 | Errors (suggestions); the section of the thing named |
| unknown type `Vec3`, suggesting `Vec2` | `unknown_type_suggest.12am` | 10 | Errors (suggestions); the section of the thing named |
| unknown variable (or function) `zzyzx`, with no suggestion | `unknown_variable.12am` | 6 | Errors (suggestions); the section of the thing named |
| unknown variable (or function) `totl`, suggesting `total` | `unknown_variable_suggest.12am` | 5 | Errors (suggestions); the section of the thing named |
| unknown `World` operation `tik`, suggesting `tick` | `unknown_world_method_suggest.12am` | 8 | Errors (suggestions); the section of the thing named |
| an `if` used as a value needs an `else` branch | `value_if_without_else.12am` | 5 | Types; Expressions |
| `Color` is a built-in name and can't be redefined | `window_builtin_color.12am` | 4 | Lexical structure: built-in names; The window |
| `WindowClosed` is a built-in name and can't be redefined | `window_builtin_event.12am` | 4 | Lexical structure: built-in names; The window |
| `Window` is a built-in name and can't be redefined | `window_builtin_window.12am` | 4 | Lexical structure: built-in names; The window |
| `Image` and `Sheet` are built-in names and can't be redefined | `image_builtin_names.12am` | 4 | Lexical structure: built-in names; Drawing: Images |
| `Image(...)` and `Sheet(...)` declaration form errors | `image_decls.12am` | 4 | Drawing: Images |
| `Image(...)` and `Sheet(...)` allowed only as top-level constants | `image_decls_place.12am` | 6 | Drawing: Images |
| non-PNG, corrupt PNG, missing file, and unreadable image files | `image_formats.12am` | 4 | Drawing: Images |
| `image.width` and `image.height` are not allowed in GPU systems | `image_gpu_width.12am` | 11 | Drawing: Images; GPU systems |
| image dimensions over 8,192 or zero | `image_limits.12am` | 4 | Drawing: Images |
| invalid image paths (absolute, `..`, backslash, non-ASCII, empty/`.` segment, case mismatch) | `image_paths.12am` | 4 | Programs and files; Drawing: Images |
| unknown image/sheet members from other toolkits (`flip_h`, `length`, `next`, etc.) | `image_toolkit_members.12am` | 9 | Drawing: Images |
| unknown functions/types from other toolkits (`load_image`, `Sprite`, `Texture`, etc.) | `image_toolkit_names.12am` | 8 | Drawing: Images |
| quarter-turn aliases on `Image` (`.rotate_90`, `.turn_right`, `.rotate`, `.transpose`, etc.) and quarter turns on a `Sheet` | `image_turn_aliases.12am` | 8 to 23 | Drawing: Images |
| written `Image(w, h, colors, rows)` errors (size, palette, row count/width, bad digit, escapes) | `image_written.12am` | 4 | Drawing: Images |
| invalid `require` paths (absolute, `..`, backslash, non-ASCII, empty/`.` segment) | `require_paths.12am` | 4 | Programs and files |
| toolkit names for rotated draws (`Draw.image_rotated`, `Draw.rect_rotated`) and radian/degree helpers (`Math.radians`, `Math.degrees`, `deg_to_rad`, etc.) | `rotation_toolkit_hints.12am` | 9 to 16 | Drawing; Built-ins: Numbers |
| `Sheet` cell size errors (zero, negative, does not divide image dimensions) | `sheet_cells.12am` | 4 | Drawing: Images |
| unknown member on a sheet (`SHEET.width`, etc.) | `sheet_members.12am` | 7 | Drawing: Images |
| `Sheet` used as a value, type, or non-integer index | `sheet_usage.12am` | 7 | Drawing: Images |
| `WindowClosed` is a built-in event and can't be emitted | `window_emit_builtin.12am` | 5 | The window: events |
| `Window.open` takes `Int` sizes: expected `Int`, found `Float` | `window_open_arguments.12am` | 4 | The window |
| `Window.open` is not allowed inside an `every` | `window_open_in_each.12am` | 9 | The window |
| `Window.open` is not allowed in a function called from a GPU system | `window_open_in_gpu.12am` | 5 | The window |
| `Window.open` has no value | `window_open_value.12am` | 4 | The window |
| can't assign to `Window.width` | `window_readonly_size.12am` | 4 | The window |
| unknown member `widht` for `Window` | `window_unknown_member.12am` | 4 | The window |
| `greet` returns nothing, so its call can't be used as a value | `void_as_value.12am` | 8 | Functions |
| `greet` returns nothing, so its call can't be used as a value (here, as an argument of `puts`) | `void_in_expression.12am` | 8 | Functions |
| `World.tick` and `World.run` are not allowed in the body of a query `every`: at the top level, nested, in a function and in a system; `World.stop` there, and a tick in a list's `each`, are fine | `world_tick_in_each.12am` | 14, 16, 23, 29 | Systems and ticks |
| statement-form `each` query migration diagnostics (`each Pos`, `each with:`, `each without:`, `each do`) | `query_each_migration.12am`, `query_each_with.12am`, `query_each_without.12am`, `query_each_do.12am` | 4 to 8 | Queries |
| `every` is a reserved keyword and can't be used as a variable name | `syntax_every_as_variable.12am` | 4 | Lexical structure: keywords |
| `Color.hex` format diagnostics (missing `#`, length, invalid digits, whitespace, control char, backtick, UTF-8) | `color_hex.12am` | 4 to 19 | The window: Color |
| `Color.hex` call diagnostics (unknown method, arity, keyword arg, non-literal/constant/interpolated, non-place assignment) | `color_hex_calls.12am` | 7 to 17 | The window: Color |
| `Color.hex` inside written `Image` palettes (inline malformed, `do` block, failed constants) | `color_hex_palette.12am` | 4 to 12 | Drawing: Images |
| `Gradient` is a built-in name and can't be redefined | `window_builtin_gradient.12am` | 4 | The window |
| `Blend` is a built-in name and can't be redefined | `window_builtin_blend.12am` | 4 | The window |
| the names other toolkits give the color helpers (`Color.mix`, `blend`, `interpolate`; `c.lighten`, `lighter`, `brighten`, `darken`, `darker`, `dim`, `brightness`, `multiply`, `scaled`, `fade`, `with_opacity`, `opacity`, `alpha`) | `color_helper_names.12am` | 8 to 23 | The window: color helpers |
| `Color` has no `*` or `+` operator (naming `c.scale(f)` and `Color.lerp(a, b, t)`); the helpers' argument counts, keywords and types; a `Float` given `c.with_alpha` | `color_helper_calls.12am` | 7 to 24 | The window: color helpers |
| `Draw.ellipse`'s arguments, its angle by name, and the names other toolkits give its options | `draw_ellipse_form.12am` | 8 to 17 | Drawing |
| `Draw` has no `oval`, `ellipse_rotated`, `polygon`, `poly`, `quad`, `path`, `curve`, `bezier`, `spline`, `arc`, `capsule`, `taper`, `stroke`; `Ellipse` and `draw_ellipse` | `draw_shape_toolkit_names.12am` | 7 to 21 | Drawing |
| `end_width:` on a shape other than `Draw.line`, given twice, or as `taper:`, `width2:`, `tip_width:`, `to_width:`, `end:`, `w2:`, `width_end:`; an unknown option of `Draw.line` | `draw_taper_options.12am` | 8 to 23 | Drawing |
| `Gradient(…)`, `Gradient.linear`, `vertical`, `horizontal`, `radial`, `circular`, `up`, `left`, `conic`, `sweep`, `angular` and any other `Gradient.NAME`; `Draw` has no `gradient`, `rect_gradient`, `gradient_rect`, `circle_gradient` | `gradient_names.12am` | 7 to 25 | The window: `Gradient`; Drawing |
| unknown field `from` (`to`, `way`) for `Gradient`, read and written; `Draw.text` and `Draw.image` take a `Color`, not a `Gradient`; a gradient where a `Color` is expected; the constructors' arguments | `gradient_values.12am` | 9 to 21 | The window: `Gradient` |
| unknown system header clause `light:` (naming `blend: Blend::Add`) | `light_clause.12am` | 4 | System header clauses |
| a system can have only one `blend:` clause | `blend_twice.12am` | 4 | System header clauses |
| `blend:` on a simulation system; `blend:` takes a constant; unknown variants of `Blend` (`Additive`, `Plus`, `Lighter`, `Alpha`, `Normal`, `Mix`, `Multiply`, `Screen`, `Subtract`); `blend:` on a draw; `Draw` has no `light`, `glow`, `blend`, `set_blend`, `blend_mode` | `light_names.12am` | 16 to 39 | System header clauses; Drawing: Light |
| `z:`, `Draw.text` and `Draw.image` in a `blend: Blend::Add` system, and in `def`s it reaches, with a note naming the light system and the call | `light_draws.12am` | 7 to 20 | System header clauses |
| `render` is a reserved keyword and can't be used as a variable or function name | `render_as_keyword.12am` | 4, 6 | Lexical structure: keywords |
| invalid `render` / `gpu` / `strict` system modifier orderings and `strict render system` without `gpu` | `render_header_gpu_order.12am`, `render_header_gpu_strict.12am`, `render_header_gpu_strict_render.12am`, `render_header_misplaced.12am`, `render_header_render_strict.12am`, `render_header_strict_gpu_order.12am`, `strict_render_system_not_gpu.12am` | 4 | Systems and ticks; GPU systems |
| `Draw.*` and `Time.alpha` outside a render system (directly, in top-level code, in constants/defaults, and through helpers) and assigning to `Time.alpha` | `render_only_in_sim.12am`, `render_alpha_assign.12am`, `render_alpha_const.12am` | 5 to 26 | Systems and ticks; Drawing |
| `render system` declared in a program that never calls `Window.open` | `render_without_window.12am` | 4 | Systems and ticks; Drawing |
| render system read-only isolation (component/resource/field/list writes, `spawn`/`despawn`/`add`/`remove`/`emit`/`on`/`rand`/`puts`/`print`/`clock`/`sleep`/`exit`/`World.*`/`Window.open`, directly and via helpers, uncalled mixed helpers, and `gpu render system` restrictions) | `render_readonly_writes.12am`, `render_readonly_effects.12am`, `render_uncalled_mixed.12am`, `render_gpu_forbidden.12am` | 5 to 48 | Systems and ticks; Drawing; GPU systems |
| `Math.lerp` and `Math.lerp_angle` argument counts, types and toolkit alias hints (`lerp`, `mix`, `lerp_angle`, `Math.mix`, `Math.angle_lerp`) | `math_lerp.12am` | 4 to 15 | Built-ins: Numbers |
| empty `()` rejected on zero-parameter `def` (top-level, spaced `()`, return type, `def -@()`) while `def +()` keeps its operator-arity error | `def_empty_parens.12am` | — | Functions; Structs |
| empty `()` rejected on zero-argument user functions/methods, optional-arg built-ins (`rand`, `srand`, `clock`, `exit`, `World.count`, `Float.round`), `World.*`, `Entity.none`, scalar/string/list methods, and fields | `call_empty_parens.12am` | — | Functions; Entities; Built-ins |
| empty `()` rejected on entity methods, `.to_s()` across value types, and `do`-block loops (`times`, `each`, `each_with_index`); ≥1-arg calls (`min`, `push`, `upto`) keep arity errors | `call_empty_parens_loops_arity.12am` | — | Functions; Entities; Built-ins |
| empty `()` rejected on `Time.alpha()`, `Window.*`, `Mouse.*`, `SHEET.*`, `Image` methods, and compile-time image/sheet size expressions | `call_empty_parens_window_images.12am` | — | The window; Drawing: Images |
| command parentheses rejected on `puts()`, `puts(…)`, `print(…)`, `emit(…)`, `spawn()`, and command-position `spawn(…)` | `command_parens.12am` | — | Entities; Built-ins: Output; Events |
| nested `spawn(…)` inside a larger expression rejected with hint to bind on the line before | `spawn_nested_parens.12am` | — | Entities |
| nested bare `spawn …` inside a larger expression rejected with hint to bind on the line before | `spawn_nested_bare.12am` | — | Entities |
| calling a zero-argument function with `()` while shadowed by a local variable, a `self` field, or a zero-parameter `self` method reports the shadow with a note on the shadowing definition | `shadow_zero_arg_call.12am` | — | Functions |
| multiple forbidden-parenthesis slips (including chained calls, nested `puts(e.despawn())`, `def`, `spawn(…)`) reported in a single pass alongside a type error | `bare_calls_single_pass.12am` | — | Errors; Functions; Entities |
