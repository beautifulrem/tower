//! Names that can connect two files in the same review unit.

use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::{Language, moved::is_block_kind, node_text, parse};

#[derive(Default)]
struct Scope<'a> {
    parent: usize,
    defines: BTreeSet<&'a str>,
    reads: BTreeSet<&'a str>,
}

/// Top-level definitions and the external names referenced by the file, including in function bodies.
pub fn top_level_names(lang: Language, src: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let Some(tree) = parse(lang, src) else { return Default::default() };
    let root = tree.root_node();
    if root.has_error() {
        return Default::default();
    }
    let mut scopes = vec![Scope::default()];
    let mut stack = vec![(root, 0)];
    while let Some((node, mut scope)) = stack.pop() {
        if let Some(pattern) = binding(node, lang) {
            bind(pattern, src, &mut scopes[scope].defines);
        }
        if is_reference(node) {
            scopes[scope].reads.insert(node_text(node, src));
        }
        if opens_scope(node.kind()) {
            scopes.push(Scope { parent: scope, ..Default::default() });
            scope = scopes.len() - 1;
        }
        stack.extend(node.named_children(&mut node.walk()).map(|child| (child, scope)));
    }
    // Unbound reads belong to the enclosing scope. A parameter in a sibling method cannot hide them.
    while scopes.len() > 1 {
        let scope = scopes.pop().expect("nested scope");
        scopes[scope.parent].reads.extend(scope.reads.difference(&scope.defines).copied());
    }
    let file = &scopes[0];
    let uses = file.reads.difference(&file.defines).copied().map(str::to_owned).collect();
    (file.defines.iter().copied().map(str::to_owned).collect(), uses)
}

fn opens_scope(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "function_declaration"
            | "function_definition"
            | "method_definition"
            | "function_expression"
            | "generator_function_declaration"
            | "generator_function"
            | "arrow_function"
            | "closure_expression"
            | "lambda"
            | "class_body"
            | "block"
            | "statement_block"
            | "declaration_list"
            | "compound_statement"
    )
}

fn binding(node: Node<'_>, lang: Language) -> Option<Node<'_>> {
    let field = match node.kind() {
        "identifier" if node.parent()?.child_by_field_name("parameter") == Some(node) => return Some(node),
        "parameters" | "formal_parameters" | "closure_parameters" | "lambda_parameters" => return Some(node),
        "variable_declarator"
        | "variable_assignment"
        | "generator_function_declaration"
        | "default_parameter"
        | "typed_default_parameter"
        | "abstract_class_declaration" => "name",
        "assignment" => "left",
        "let_declaration" | "parameter" | "required_parameter" | "optional_parameter" => "pattern",
        kind if is_block_kind(kind, lang) => "name",
        _ => return None,
    };
    node.child_by_field_name(field)
}

/// Follow the binding side of a pattern. Keys, types and default values are not bindings.
fn bind<'a>(pattern: Node<'_>, src: &'a str, names: &mut BTreeSet<&'a str>) {
    let mut stack = vec![pattern];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier"
            | "type_identifier"
            | "variable_name"
            | "word"
            | "shorthand_property_identifier_pattern"
            | "shorthand_field_identifier" => {
                names.insert(node_text(node, src));
            }
            "pair_pattern" => stack.extend(node.child_by_field_name("value")),
            "assignment_pattern" | "object_assignment_pattern" => stack.extend(node.child_by_field_name("left")),
            "field_pattern" => {
                stack.extend(node.child_by_field_name("pattern").or_else(|| node.child_by_field_name("name")))
            }
            "typed_parameter" => stack.extend(node.named_child(0)),
            "parameters"
            | "formal_parameters"
            | "closure_parameters"
            | "lambda_parameters"
            | "array_pattern"
            | "object_pattern"
            | "rest_pattern"
            | "tuple_pattern"
            | "list_pattern"
            | "pattern_list"
            | "slice_pattern"
            | "mut_pattern"
            | "ref_pattern"
            | "list_splat_pattern"
            | "dictionary_splat_pattern" => {
                stack.extend(node.named_children(&mut node.walk()));
            }
            "struct_pattern" | "tuple_struct_pattern" => {
                let ty = node.child_by_field_name("type");
                stack.extend(node.named_children(&mut node.walk()).filter(|n| Some(*n) != ty));
            }
            _ => {}
        }
    }
}

fn is_reference(node: Node<'_>) -> bool {
    match node.kind() {
        "command_name" | "variable_name" | "type_identifier" | "shorthand_property_identifier" => true,
        "identifier" => node.parent().is_none_or(|parent| {
            parent.child_by_field_name("attribute") != Some(node) && parent.child_by_field_name("alias") != Some(node)
        }),
        _ => false,
    }
}
