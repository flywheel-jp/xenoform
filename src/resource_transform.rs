use crate::{eprintln_exit, wrap_with_paren};
use hcl_edit::Decorate;
use hcl_edit::expr::{Expression, TraversalOperator};
use hcl_edit::structure::{Block, BlockLabel, Body, Structure};
use hcl_edit::visit_mut::{self, VisitMut};
use std::collections::HashSet;

#[derive(Clone)]
pub struct ResourceTransform {
    name: String,
    resource_type_pattern: String,
    exclude_resource_type_patterns: Vec<String>,
    delete_paths: Vec<String>,
    merge: Body,
}

impl ResourceTransform {
    pub fn parse(block: &Block) -> Self {
        let [BlockLabel::String(name)] = &block.labels[..] else {
            eprintln_exit!(
                "A resource_transform block must have exactly one string label (its name)."
            );
        };
        let mut resource_type_pattern = None;
        let mut exclude_resource_type_patterns = Vec::new();
        let mut delete_paths = Vec::new();
        let mut merge = None;
        for structure in &block.body {
            match structure {
                Structure::Attribute(attr) => match attr.key.as_str() {
                    "resource_type_pattern" => {
                        if resource_type_pattern.is_some() {
                            eprintln_exit!(
                                "Duplicate resource_type_pattern in resource_transform '{}'. (This shouldn't happen because HCL2 parsing rejects duplicate attributes.)",
                                name.as_str()
                            );
                        }
                        resource_type_pattern = Some(string_value(&attr.value, attr.key.as_str()));
                    }
                    "exclude_resource_type_patterns" => {
                        exclude_resource_type_patterns =
                            string_list_value(&attr.value, attr.key.as_str());
                    }
                    "delete_paths" => {
                        delete_paths = string_list_value(&attr.value, attr.key.as_str());
                    }
                    key => {
                        eprintln_exit!(
                            "Unknown attribute '{}' in resource_transform '{}'.",
                            key,
                            name.as_str()
                        );
                    }
                },
                Structure::Block(merge_block) if merge_block.ident.as_str() == "merge" => {
                    if merge.is_some() || !merge_block.labels.is_empty() {
                        eprintln_exit!(
                            "resource_transform '{}' must have at most one unlabeled merge block.",
                            name.as_str()
                        );
                    }
                    merge = Some(merge_block.body.clone());
                }
                Structure::Block(other) => {
                    eprintln_exit!(
                        "Unknown block '{}' in resource_transform '{}'.",
                        other.ident,
                        name.as_str()
                    );
                }
            }
        }
        let Some(resource_type_pattern) = resource_type_pattern else {
            eprintln_exit!(
                "resource_transform '{}' must set resource_type_pattern.",
                name.as_str()
            );
        };
        let has_merge = merge.as_ref().is_some_and(|merge| !merge.is_empty());
        if delete_paths.is_empty() && !has_merge {
            eprintln_exit!(
                "resource_transform '{}' must specify at least one delete path or a non-empty merge block.",
                name.as_str()
            );
        }
        for path in &delete_paths {
            if path.is_empty() || path.split('.').any(str::is_empty) {
                eprintln_exit!(
                    "Invalid delete path '{}' in resource_transform '{}'.",
                    path,
                    name.as_str()
                );
            }
        }
        Self {
            name: name.as_str().to_owned(),
            resource_type_pattern,
            exclude_resource_type_patterns,
            delete_paths,
            merge: merge.unwrap_or_default(),
        }
    }

    fn matches(&self, resource_type: &str) -> bool {
        wildcard_matches(&self.resource_type_pattern, resource_type)
            && !self
                .exclude_resource_type_patterns
                .iter()
                .any(|pattern| wildcard_matches(pattern, resource_type))
    }

    fn apply(&self, body: &mut Body) {
        let input = body.clone();
        for path in &self.delete_paths {
            delete_path(body, path, &self.name);
        }
        merge_body(body, self.merge.clone(), &input, &self.name);
    }
}

pub fn collect(
    block: &Block,
    transforms: &mut Vec<ResourceTransform>,
    names: &mut HashSet<String>,
) {
    let transform = ResourceTransform::parse(&block);
    if !names.insert(transform.name.clone()) {
        eprintln_exit!("Duplicate resource_transform name '{}'.", transform.name);
    }
    transforms.push(transform);
}

pub fn convert_resources(transforms: &[ResourceTransform], body: &mut Body) {
    body.remove_blocks("resource_transform");
    for resource in body.get_blocks_mut("resource") {
        let Some((resource_type, resource_name)) = resource_labels(&resource.labels) else {
            continue;
        };
        let rendered = Body::from_iter([resource.clone()]).to_string();
        let block_start = format!("resource \"{resource_type}\"");
        let old_prefix = rendered
            .find(&block_start)
            .map(|index| rendered[..index].to_owned())
            .unwrap_or_default();
        let ignored = ignored_transforms(&old_prefix, transforms, &resource_type, &resource_name);
        let mut applied = Vec::new();
        for transform in transforms {
            if !ignored.contains(&transform.name) && transform.matches(&resource_type) {
                transform.apply(&mut resource.body);
                applied.push(&transform.name);
            }
        }
        if !applied.is_empty() {
            let comments = applied
                .iter()
                .map(|name| format!("  # xenoform: applied resource_transform \"{name}\""))
                .collect::<Vec<_>>()
                .join("\n");
            prepend_body_comments(&mut resource.body, &comments);
        }
    }
}

fn prepend_body_comments(body: &mut Body, comments: &str) {
    let Some(first) = body.get(0) else {
        body.decor_mut().set_prefix(format!("\n{comments}"));
        return;
    };
    let rendered = Body::from_iter([first.clone()]).to_string();
    let start = match &first {
        Structure::Attribute(attribute) => attribute.key.as_str(),
        Structure::Block(block) => block.ident.as_str(),
    };
    let old_prefix = rendered
        .find(start)
        .map(|index| rendered[..index].to_owned())
        .unwrap_or_default();
    let preserved = old_prefix.trim();
    let prefix = if preserved.is_empty() {
        format!("{comments}\n  ")
    } else {
        format!("{comments}\n  {preserved}\n  ")
    };
    body.get_mut(0).unwrap().decor_mut().set_prefix(prefix);
}

fn ignored_transforms(
    prefix: &str,
    transforms: &[ResourceTransform],
    resource_type: &str,
    resource_name: &str,
) -> HashSet<String> {
    const DIRECTIVE: &str = "xenoform: ignore resource_transform";
    let mut ignored = HashSet::new();
    for line in prefix.lines() {
        let Some(comment) = line.trim().strip_prefix('#') else {
            continue;
        };
        let Some(directive) = comment.trim().strip_prefix(DIRECTIVE) else {
            continue;
        };
        let directive = directive.trim();
        let Some(name) = directive
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'))
            .filter(|name| !name.is_empty() && !name.contains('"'))
        else {
            eprintln_exit!(
                "Invalid resource_transform ignore comment on resource '{}.{}'. Expected: # {} \"name\"",
                resource_type,
                resource_name,
                DIRECTIVE
            );
        };
        if !transforms.iter().any(|transform| transform.name == name) {
            eprintln_exit!(
                "Unknown resource_transform '{}' in ignore comment on resource '{}.{}'.",
                name,
                resource_type,
                resource_name
            );
        }
        ignored.insert(name.to_owned());
    }
    ignored
}

fn resource_labels(labels: &[BlockLabel]) -> Option<(&str, &str)> {
    let [
        BlockLabel::String(resource_type),
        BlockLabel::String(resource_name),
    ] = labels
    else {
        return None;
    };
    Some((resource_type.as_str(), resource_name.as_str()))
}

fn string_value(expr: &Expression, field: &str) -> String {
    let Expression::String(value) = expr else {
        eprintln_exit!("{} must be a string literal.", field);
    };
    value.as_str().to_owned()
}

fn string_list_value(expr: &Expression, field: &str) -> Vec<String> {
    let Expression::Array(array) = expr else {
        eprintln_exit!("{} must be a list of string literals.", field);
    };
    array
        .iter()
        .map(|element| string_value(element, field))
        .collect()
}

fn wildcard_matches(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let value: Vec<char> = value.chars().collect();
    let mut matches = vec![false; value.len() + 1];
    matches[0] = true;
    for token in pattern {
        let mut next = vec![false; value.len() + 1];
        if token == '*' {
            next[0] = matches[0];
            for i in 1..=value.len() {
                next[i] = matches[i] || next[i - 1];
            }
        } else {
            for i in 1..=value.len() {
                next[i] = matches[i - 1] && token == value[i - 1];
            }
        }
        matches = next;
    }
    matches[value.len()]
}

fn unlabeled_block_indices(body: &Body, name: &str) -> Vec<usize> {
    body.iter()
        .enumerate()
        .filter_map(|(index, structure)| match structure {
            Structure::Block(block) if block.ident.as_str() == name && block.labels.is_empty() => {
                Some(index)
            }
            _ => None,
        })
        .collect()
}

fn delete_path(body: &mut Body, path: &str, transform_name: &str) {
    let mut components = path.split('.');
    let leaf = components.next_back().unwrap();
    let mut current = body;
    for component in components {
        let mut matching = unlabeled_block_indices(current, component);
        if matching.is_empty() {
            return;
        }
        if matching.len() != 1 {
            eprintln_exit!(
                "Cannot traverse non-singleton block '{}' in delete path '{}' of resource_transform '{}'.",
                component,
                path,
                transform_name
            );
        }
        let index = matching.pop().unwrap();
        let Structure::Block(block) = current.get_mut(index).unwrap() else {
            unreachable!()
        };
        current = &mut block.body;
    }
    current.remove_attribute(leaf);
    let matching: Vec<usize> = current
        .iter()
        .enumerate()
        .filter_map(|(i, structure)| match structure {
            Structure::Block(block) if block.ident.as_str() == leaf => Some(i),
            _ => None,
        })
        .collect();
    if matching.len() > 1
        || matching.first().is_some_and(|index| {
            matches!(current.get(*index), Some(Structure::Block(block)) if !block.labels.is_empty())
        })
    {
        eprintln_exit!(
            "Cannot delete non-singleton or labeled block '{}' in delete path '{}' of resource_transform '{}'.",
            leaf,
            path,
            transform_name
        );
    }
    if let Some(index) = matching.first() {
        current.remove(*index);
    }
}

fn merge_body(target: &mut Body, patch: Body, input: &Body, transform_name: &str) {
    for structure in patch {
        match structure {
            Structure::Attribute(mut attr) => {
                SourceVisitor { input }.visit_expr_mut(&mut attr.value);
                if let Some(mut old) = target.get_attribute_mut(attr.key.as_str()) {
                    *old.value_mut() = attr.value;
                } else {
                    target.push(attr);
                }
            }
            Structure::Block(block) => {
                if !block.labels.is_empty() {
                    eprintln_exit!(
                        "Labeled blocks cannot be merged by resource_transform '{}'.",
                        transform_name
                    );
                }
                let name = block.ident.as_str().to_owned();
                let mut matching = unlabeled_block_indices(target, &name);
                if matching.len() > 1 {
                    eprintln_exit!(
                        "Cannot merge non-singleton block '{}' in resource_transform '{}'.",
                        name,
                        transform_name
                    );
                }
                if let Some(index) = matching.pop() {
                    let Structure::Block(target_block) = target.get_mut(index).unwrap() else {
                        unreachable!()
                    };
                    merge_body(&mut target_block.body, block.body, input, transform_name);
                } else {
                    let mut block = block;
                    SourceVisitor { input }.visit_body_mut(&mut block.body);
                    target.push(block);
                }
            }
        }
    }
}

fn singleton_block<'a>(body: &'a Body, path: &[String]) -> Option<&'a Body> {
    let mut current = body;
    for component in path {
        let mut blocks = current
            .blocks()
            .filter(|block| block.ident.as_str() == component && block.labels.is_empty());
        let block = blocks.next()?;
        if blocks.next().is_some() {
            return None;
        }
        current = &block.body;
    }
    Some(current)
}

struct SourceVisitor<'a> {
    input: &'a Body,
}

impl VisitMut for SourceVisitor<'_> {
    fn visit_expr_mut(&mut self, expr: &mut Expression) {
        if let Some(components) = source_components(expr)
            && !is_namespaced(components[0])
        {
            let path = components
                .iter()
                .map(|component| (*component).to_owned())
                .collect::<Vec<_>>();
            let replacement = lookup_source(self.input, &path)
                .cloned()
                .unwrap_or_else(|| "null".parse().unwrap());
            *expr = wrap_with_paren(replacement);
            return;
        }
        visit_mut::visit_expr_mut(self, expr);
    }
}

fn is_namespaced(name: &str) -> bool {
    matches!(
        name,
        "var" | "local" | "each" | "count" | "module" | "data" | "path" | "terraform" | "self"
    )
}

fn source_components(expr: &Expression) -> Option<Vec<&str>> {
    if let Expression::Variable(variable) = expr {
        return Some(vec![variable.as_str()]);
    }
    let Expression::Traversal(traversal) = expr else {
        return None;
    };
    let Expression::Variable(variable) = &traversal.expr else {
        return None;
    };
    let mut result = vec![variable.as_str()];
    for operator in &traversal.operators {
        let TraversalOperator::GetAttr(attr) = &**operator else {
            return None;
        };
        result.push(attr.value().as_str());
    }
    Some(result)
}

fn lookup_source<'a>(body: &'a Body, path: &[String]) -> Option<&'a Expression> {
    if path.len() == 1 {
        return body
            .get_attribute(&path[0])
            .map(|attribute| &attribute.value);
    }
    let (last, parents) = path.split_last()?;
    let parent = singleton_block(body, parents)?;
    parent.get_attribute(last).map(|attribute| &attribute.value)
}
