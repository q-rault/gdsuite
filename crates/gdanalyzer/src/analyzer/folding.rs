//! Which expressions are constant in Godot, whether or not the port holds
//! their value.
//!
//! Godot has two answers. `reduce_expression` folds an expression at once
//! (`is_constant`): [`Node::folded`], what a parameter's default value or a
//! match pattern asks for. `make_expression_reduced_value` also takes what is
//! made of array and dictionary literals: [`Analyzer::reduces`], what a
//! constant or an annotation asks for.
//!
//! `Some(true)` holds for a script Godot accepts: an operation the port
//! doesn't compute is taken as valid. `None` is what the port can't tell.

use super::*;

/// Whether all of them are constant.
fn all(constant: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut known = true;
    for one in constant {
        match one {
            Some(true) => {}
            Some(false) => return Some(false),
            None => known = false,
        }
    }
    known.then_some(true)
}

/// The functions Godot calls on constants while it analyzes a script.
pub(super) fn is_constant_function(name: &str) -> bool {
    match gdscript_function(name) {
        Some(_) => matches!(
            name,
            "convert" | "type_exists" | "char" | "ord" | "Color8" | "len" | "is_instance_of"
        ),
        None => MATH_UTILITIES.contains(&name),
    }
}

impl Analyzer<'_> {
    /// Whether Godot has `expr` constant once reduced, though its value
    /// isn't held here.
    pub(super) fn is_opaque_constant(&self, expr: NodeId) -> bool {
        let node = self.node(expr);
        !node.is_constant && node.folded == Some(true)
    }

    /// Whether Godot has `expr` constant once reduced, whoever holds its value.
    pub(super) fn is_folded(&self, expr: NodeId) -> bool {
        self.node(expr).folded == Some(true)
    }

    /// Reduces the operands of an expression whose own errors tell if it is
    /// constant.
    pub(super) fn reduce_operands(&mut self, kind: &Kind) {
        match kind {
            Kind::Call { arguments, .. } => {
                for a in arguments {
                    self.reduce_expression(*a, false);
                }
            }
            Kind::Cast {
                operand: Some(o), ..
            } => self.reduce_expression(*o, false),
            _ => {}
        }
    }

    /// [`Node::folded`] of an expression that was just reduced. `failed`:
    /// Godot reported an error about it, not about its operands.
    pub(super) fn folds(&self, expr: NodeId, failed: bool) -> Option<bool> {
        let node = self.node(expr);
        if node.is_constant {
            return Some(true);
        }
        let operand = |o: &Option<NodeId>| o.and_then(|o| self.node(o).folded);
        match &node.kind {
            // Set with what the name was found to be.
            Kind::Identifier { .. } => node.folded,
            Kind::Literal { .. } => Some(true),
            Kind::Preload { path, .. } => operand(path),
            Kind::UnaryOp { operand: o, .. } | Kind::TypeTest { operand: o, .. } => operand(o),
            Kind::Await { to_await } => {
                let t = self.dt((*to_await)?);
                if !t.unknown
                    && t.kind == TypeKind::Builtin
                    && t.builtin_type == VariantType::Signal
                {
                    return Some(false);
                }
                operand(to_await)
            }
            Kind::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => all([condition, true_expr, false_expr].map(operand)),
            Kind::BinaryOp { left, right, .. } => {
                let not_shared =
                    |o: &Option<NodeId>| self.value_type((*o)?).map(|t| !is_type_shared(t));
                let operands = all([left, right].map(operand));
                match self.rules().folds_shared_operations {
                    false if operands != Some(false) => {
                        all([operands, not_shared(left), not_shared(right)])
                    }
                    _ => operands,
                }
            }
            Kind::Cast { operand: o, .. } => match operand(o)? {
                true => self.cast_is_constant(expr, failed),
                false => Some(false),
            },
            Kind::Call {
                callee,
                arguments,
                function_name,
                is_super,
                ..
            } => {
                let is_named =
                    callee.is_some_and(|c| matches!(self.node(c).kind, Kind::Identifier { .. }));
                let folds = match VariantType::from_name(function_name) {
                    Some(t) => !is_type_shared(t),
                    None => is_constant_function(function_name),
                };
                if *is_super || !is_named || !folds {
                    return Some(false);
                }
                let arguments = all(arguments.iter().map(|a| self.node(*a).folded));
                if arguments == Some(true) && failed {
                    return Some(false);
                }
                arguments
            }
            Kind::Subscript {
                base: Some(base),
                index: Some(index),
                is_attribute: true,
            } => {
                let base_type = self.dt(*base);
                if self.is_folded(*base) && !base_type.is_meta_type {
                    return self.has_element(*base, *index, true);
                }
                let unknown = base_type.unknown || self.dt(expr).unknown;
                self.node(*index)
                    .folded
                    .or_else(|| (!unknown).then_some(false))
            }
            Kind::Subscript { base, index, .. } => match all([base, index].map(operand))? {
                // Godot reports an element it doesn't find.
                true => Some(self.has_element((*base)?, (*index)?, false) != Some(false)),
                false => Some(false),
            },
            Kind::Error { .. } => None,
            // Literals of shared values, `self`, nodes, lambdas.
            _ => Some(false),
        }
    }

    /// A constant cast to a built-in type or an enum is one.
    fn cast_is_constant(&self, expr: NodeId, failed: bool) -> Option<bool> {
        let t = self.dt(expr);
        if t.unknown {
            return None;
        }
        Some(
            !failed
                && matches!(
                    t.kind,
                    TypeKind::Builtin | TypeKind::Enum | TypeKind::Variant
                ),
        )
    }

    /// The type of the value of a constant expression.
    fn value_type(&self, expr: NodeId) -> Option<VariantType> {
        Self::node_value_type(self.node(expr)).or_else(|| {
            let (tree, value) = self.value_of(expr)?;
            Self::node_value_type(&tree[value])
        })
    }

    fn node_value_type(node: &Node) -> Option<VariantType> {
        if node.is_constant {
            return Some(variant_type_of(&node.reduced_value));
        }
        let t = &node.datatype;
        match t.kind {
            _ if t.unknown || !t.is_hard_type() => None,
            TypeKind::Enum if t.is_meta_type => Some(VariantType::Dictionary),
            TypeKind::Enum => Some(VariantType::Int),
            TypeKind::Builtin => Some(t.builtin_type),
            TypeKind::Native | TypeKind::Class | TypeKind::Script => Some(VariantType::Object),
            _ => None,
        }
    }

    /// The expression that gives a constant expression its value, and its
    /// tree: the initializer of the constant it names, the element of a
    /// literal, or itself.
    fn value_of(&self, expr: NodeId) -> Option<(&Tree, NodeId)> {
        match &self.node(expr).kind {
            Kind::Identifier {
                source: IdentifierSource::LocalConstant,
                source_node: Some(constant),
                ..
            } => self.value_of(self.assignable(*constant)?.initializer?),
            Kind::Identifier { .. } => match self.constant_sources.get(&expr)? {
                (None, constant) => self.value_of(self.assignable(*constant)?.initializer?),
                (Some(script), constant) => match &script.tree[*constant].kind {
                    Kind::Constant(a) => Some((&script.tree, a.initializer?)),
                    _ => None,
                },
            },
            Kind::Subscript {
                index: Some(name),
                is_attribute: true,
                ..
            } if self.constant_sources.contains_key(name) => self.value_of(*name),
            Kind::Subscript {
                base: Some(base),
                index: Some(index),
                is_attribute,
            } => {
                let (tree, container) = self.value_of(*base)?;
                let key = self.key(*index, *is_attribute)?;
                let element = match &tree[container].kind {
                    Kind::Array { elements } => match key {
                        Variant::Int(i) if i < 0 => {
                            *elements.get(usize::try_from(elements.len() as i64 + i).ok()?)?
                        }
                        Variant::Int(i) => *elements.get(usize::try_from(i).ok()?)?,
                        _ => return None,
                    },
                    Kind::Dictionary { elements, .. } => elements.iter().find_map(|(k, v)| {
                        let k = &tree[(*k)?];
                        (k.is_constant && k.reduced_value.same_key(&key)).then_some(*v)?
                    })?,
                    _ => return None,
                };
                // Only this script's names are known here.
                match std::ptr::eq(tree, &self.p.tree) {
                    true => self.value_of(element),
                    false => Some((tree, element)),
                }
            }
            _ => Some((&self.p.tree, expr)),
        }
    }

    /// The value of an index, or the name of an attribute.
    fn key(&self, index: NodeId, is_attribute: bool) -> Option<Variant> {
        let node = self.node(index);
        match is_attribute {
            true => Some(Variant::StringName(self.name(index))),
            false => node.is_constant.then(|| node.reduced_value.clone()),
        }
    }

    /// Whether the value of a constant expression has an attribute, or an
    /// element at an index.
    fn has_element(&self, base: NodeId, index: NodeId, is_attribute: bool) -> Option<bool> {
        let key = self.key(index, is_attribute);
        let base_type = self.dt(base);
        let value_type = self.value_type(base)?;
        if value_type == VariantType::Dictionary {
            let key = key?;
            if base_type.kind == TypeKind::Enum && !base_type.unknown {
                let values = &base_type.enum_values;
                return Some(values.iter().any(|(name, _)| key.as_str() == Some(name)));
            }
            let (tree, literal) = self.value_of(base)?;
            let Kind::Dictionary { elements, .. } = &tree[literal].kind else {
                return None;
            };
            let missing = all(elements.iter().map(|(k, _)| {
                let k = k.map(|k| &tree[k]).filter(|k| k.is_constant)?;
                Some(!k.reduced_value.same_key(&key))
            }));
            return missing.map(|missing| !missing);
        }
        if is_attribute {
            let name = self.name(index);
            if value_type == VariantType::Object {
                // A script isn't compiled yet: it has nothing but constants.
                return match base_type.is_meta_type {
                    true if name == "new" => Some(true),
                    true => self.node(index).folded,
                    false => None,
                };
            }
            let info = self.e.builtins.get(value_type.name())?;
            return Some(info.members.contains_key(&name) || info.methods.contains_key(&name));
        }
        match (value_type, self.literal_length(base), key?) {
            (VariantType::Array, Some(len), Variant::Int(i)) => Some((-len..len).contains(&i)),
            _ => None,
        }
    }

    /// The number of elements of the array literal a constant expression holds.
    fn literal_length(&self, expr: NodeId) -> Option<i64> {
        let (tree, literal) = self.value_of(expr)?;
        match &tree[literal].kind {
            Kind::Array { elements } => Some(elements.len() as i64),
            _ => None,
        }
    }

    /// Whether Godot finds `expr` constant where a constant or an annotation
    /// needs it (`make_expression_reduced_value`), once reduced.
    pub(super) fn reduces(&self, expr: NodeId) -> Option<bool> {
        let node = self.node(expr);
        if node.folded == Some(true) {
            return Some(true);
        }
        let operand = |o: &Option<NodeId>| o.and_then(|o| self.reduces(o));
        match &node.kind {
            Kind::Array { elements } => all(elements.iter().map(|e| self.reduces(*e))),
            Kind::Dictionary { elements, .. } => all(elements
                .iter()
                .flat_map(|(key, value)| [operand(key), operand(value)])),
            Kind::Subscript {
                base: Some(base),
                index: Some(index),
                is_attribute,
            } => {
                let operands = match is_attribute {
                    true => self.reduces(*base),
                    false => all([self.reduces(*base), self.reduces(*index)]),
                };
                match operands? {
                    true => self.has_element(*base, *index, *is_attribute),
                    false => Some(false),
                }
            }
            Kind::Call {
                callee: Some(callee),
                arguments,
                function_name,
                is_super: false,
                ..
            } if matches!(function_name.as_str(), "Array" | "Dictionary")
                && matches!(self.node(*callee).kind, Kind::Identifier { .. }) =>
            {
                all(arguments.iter().map(|a| self.reduces(*a)))
            }
            // Godot 4.6 stops here.
            _ if !self.rules().reduces_container_operations_later => node.folded,
            Kind::BinaryOp {
                operation,
                left: Some(left),
                right: Some(right),
            } => {
                if let Some(value) = self.null_object_operation(expr) {
                    return Some(value.is_some());
                }
                match all([self.reduces(*left), self.reduces(*right)])? {
                    true => self.operation_is_valid(*operation, *left, *right),
                    false => Some(false),
                }
            }
            Kind::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => all([condition, true_expr, false_expr].map(operand)),
            Kind::Cast {
                operand: Some(o), ..
            } => match self.reduces(*o)? {
                true => {
                    let t = self.dt(expr);
                    match self.cast_is_constant(expr, false)? {
                        true if t.kind == TypeKind::Builtin => {
                            let from = self.value_type(*o)?;
                            let info = self.e.builtins.get(t.builtin_type.name())?;
                            let operand = DataType::builtin(from, TypeSource::AnnotatedExplicit);
                            Some(from == t.builtin_type || constructs(info, &[operand]))
                        }
                        cast => Some(cast),
                    }
                }
                false => Some(false),
            },
            Kind::TypeTest { operand: o, .. } => operand(o),
            _ => node.folded,
        }
    }

    /// Whether `Variant::evaluate` has an operator for two constants.
    fn operation_is_valid(&self, op: BinaryOp, left: NodeId, right: NodeId) -> Option<bool> {
        let (lt, rt) = (self.value_type(left)?, self.value_type(right)?);
        let equality = matches!(op, BinaryOp::CompEqual | BinaryOp::CompNotEqual);
        if equality && (lt == VariantType::Nil || rt == VariantType::Nil) {
            return Some(true);
        }
        if op == BinaryOp::Modulo && lt == VariantType::String {
            // A format takes as many values as it has places. The port
            // doesn't check their types.
            let format = self.node(left).reduced_value.as_str()?.replace("%%", "");
            let places = format.matches('%').count() as i64;
            let fits = format.contains('*') || self.literal_length(right)? == places;
            return if fits { None } else { Some(false) };
        }
        if lt == VariantType::Object || rt == VariantType::Object {
            return None;
        }
        let valid = self
            .e
            .operator_return(op_name(op), lt.name(), rt.name())
            .is_some();
        Some(valid)
    }
}
