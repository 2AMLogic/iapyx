//! A constant function called where a parameter, a range bound or a
//! generate condition is evaluated (IEEE 1364-2005 §10.3.5; IEEE 1800
//! §13.4).
//!
//! The function runs through the typing layer's evaluator. Its arguments
//! are read in the scope the call is written in, and the names of its body
//! in the scope the function was declared in, each for the instance at
//! hand: a parameter the body reads is resolved when it is read, so it
//! takes the value this instance gives it, and a cycle through the call is
//! reported as one.

use std::cell::RefCell;
use std::rc::Rc;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::Sign;

use super::super::eval::Constants;
use super::{super::loc, Builder, Context, Found, GenerateKind, Item, ScopeId, ScopeKind};
use crate::design::{Code, Diagnostic, Element, Section, Type};
use crate::elab::plan::param::ResolvedType;
use crate::elab::plan::value::Value;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, VectorType,
};
use crate::typing::scope::{Binding, Resolver};
use crate::typing::{Diagnostics, Evaluator, Value as Typed};

/// A scope of the hierarchy as typing reads it: the parameters and the loop
/// indices of the scope and of the generate blocks around it up to its
/// module instance, and the functions declared on the way.
struct ScopeView<'a> {
    builder: Rc<RefCell<&'a mut Builder>>,
    design: &'a super::super::Plan,
    scope: ScopeId,
    /// The scope the functions this one calls were declared in: another
    /// one when the call is written inside a generate block.
    declared_in: Option<Rc<ScopeView<'a>>>,
}

impl Resolver for ScopeView<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else {
            return None;
        };
        let name = super::super::simple_name(name);
        let found = self
            .builder
            .borrow_mut()
            .find_constant(self.design, self.scope, &name, None);
        match found {
            Some(Found::Index(value)) => {
                let Value::Int(bits, sign) = Value::integer(value) else {
                    return None;
                };
                Some(Binding::constant(
                    DataType::vector(bits.width(), sign),
                    Typed::Int(bits, sign),
                ))
            }
            Some(Found::Parameter(value, ty)) => binding(&value, &ty),
            None => self.variable(&name),
        }
    }

    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        let [name] = path else {
            return None;
        };
        self.builder
            .borrow()
            .function(self.design, self.scope, &super::super::simple_name(name))
            .map(|(function, _)| function)
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        self.declared_in
            .as_deref()
            .map(|scope| scope as &dyn Resolver)
    }
}

impl ScopeView<'_> {
    /// A net or a variable the scope, or the generate blocks around it up
    /// to its module instance, declares. It holds no constant, so the
    /// typing layer reports a read of it in the body of the function.
    fn variable(&self, name: &str) -> Option<Binding> {
        let declares = |node: &SyntaxNode| {
            node.child_nodes(SyntaxKind::DECL_ITEM)
                .filter_map(ast::DeclItem::cast)
                .any(|declared| {
                    declared
                        .name()
                        .is_some_and(|declared| super::super::simple_name(declared) == name)
                })
        };
        let mut current = Some(self.scope);
        let mut found = None;
        while let Some(id) = current {
            let state = &self.builder.borrow().scopes[id];
            let (items, walk_up): (Vec<SyntaxNode>, bool) = match &state.scope.kind {
                ScopeKind::Generate { .. } => (
                    state
                        .scope
                        .items
                        .iter()
                        .filter_map(|item| match item {
                            GenerateKind::Item(Item::Var(decl)) => Some(decl.syntax().clone()),
                            GenerateKind::Item(Item::Net(decl)) => Some(decl.syntax().clone()),
                            GenerateKind::Item(Item::Port(decl)) => Some(decl.syntax().clone()),
                            _ => None,
                        })
                        .collect(),
                    true,
                ),
                kind => {
                    let definition = match kind {
                        ScopeKind::Top => self.design.definition(&state.scope.name)?,
                        ScopeKind::Instance { definition } => *definition,
                        _ => return None,
                    };
                    (
                        self.design.definitions[definition]
                            .items
                            .iter()
                            .filter_map(|item| match item {
                                Item::Var(_) | Item::Net(_) | Item::Port(_) => {
                                    Some(item.syntax().clone())
                                }
                                _ => None,
                            })
                            .collect(),
                        false,
                    )
                }
            };
            found = items.into_iter().find(|node| declares(node));
            if found.is_some() || !walk_up {
                break;
            }
            current = state.scope.parent;
        }
        let node = found?;
        let mut diagnostics = Diagnostics::new();
        let ty = Evaluator::new(self, &mut diagnostics)
            .type_in(&node)
            .filter(|ty| *ty != DataType::Error)
            .unwrap_or(DataType::logic());
        Some(Binding::variable(ty))
    }
}

/// The element of an integral type of the design.
fn element_of(element: Element) -> ElementType {
    match element {
        Element::Logic => ElementType::Logic,
        Element::Bit => ElementType::Bit,
        Element::Integer => ElementType::Integer,
        Element::Time => ElementType::Time,
        Element::Byte => ElementType::Byte,
        Element::ShortInt => ElementType::Shortint,
        Element::Int => ElementType::Int,
        Element::LongInt => ElementType::Longint,
        Element::Real
        | Element::ShortReal
        | Element::RealTime
        | Element::String
        | Element::Event
        | Element::Error => {
            unreachable!("an integral element")
        }
    }
}

fn range_of(left: i64, right: i64) -> Range {
    Range::new(i128::from(left), i128::from(right))
}

/// A type of the design as typing reads it: the value of a type parameter.
fn data_type(ty: &Type) -> DataType {
    let base = match ty.element {
        Element::Real => DataType::real(),
        Element::ShortReal => DataType::shortreal(),
        Element::RealTime => DataType::realtime(),
        Element::String => DataType::String,
        Element::Event => DataType::Event,
        Element::Error => DataType::Error,
        element => DataType::Vector(VectorType {
            element: element_of(element),
            sign: if ty.signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
            dims: ty
                .packed
                .iter()
                .map(|dim| range_of(dim.left, dim.right))
                .collect(),
        }),
    };
    if ty.unpacked.is_empty() {
        base
    } else {
        DataType::Array(ArrayType {
            element: Box::new(base),
            dims: ty
                .unpacked
                .iter()
                .map(|dim| ArrayDimension::Fixed(range_of(dim.left, dim.right)))
                .collect(),
        })
    }
}

/// The type a parameter took in the instance, as typing reads it.
fn parameter_type(value: &Value, ty: &ResolvedType) -> Option<DataType> {
    Some(match ty {
        ResolvedType::Integral {
            sign,
            range,
            element,
            ..
        } => DataType::Vector(VectorType {
            element: element_of(*element),
            sign: *sign,
            dims: range
                .iter()
                .map(|&(left, right)| Range::new(left, right))
                .collect(),
        }),
        ResolvedType::Signing(sign) => match value {
            Value::Int(bits, _) => DataType::vector(bits.width(), *sign),
            _ => return None,
        },
        ResolvedType::Real => DataType::real(),
        ResolvedType::String => DataType::String,
        ResolvedType::Array {
            left,
            right,
            element,
        } => {
            let Value::Array { elements, .. } = value else {
                return None;
            };
            DataType::Array(ArrayType {
                element: Box::new(parameter_type(elements.first()?, element)?),
                dims: vec![ArrayDimension::Fixed(Range::new(*left, *right))],
            })
        }
        ResolvedType::Inferred => match value {
            Value::Int(bits, sign) => DataType::vector(bits.width(), *sign),
            Value::Real(_) => DataType::real(),
            Value::Str(_) => DataType::String,
            Value::Array { .. } | Value::Type(_) | Value::Error => return None,
        },
        ResolvedType::Type | ResolvedType::Error => return None,
    })
}

/// A value of elaboration as typing holds it.
fn typed_value(value: &Value) -> Option<Typed> {
    match value {
        Value::Int(bits, sign) => Some(Typed::Int(bits.clone(), *sign)),
        Value::Real(real) => Some(Typed::Real(*real)),
        Value::Str(bytes) => Some(Typed::Str(bytes.clone())),
        Value::Array { elements, .. } => Some(Typed::Array(
            elements.iter().map(typed_value).collect::<Option<_>>()?,
        )),
        Value::Type(_) | Value::Error => None,
    }
}

/// A parameter of the instance as typing reads it. `None` for one whose
/// value could not be evaluated: its own diagnostic stands.
fn binding(value: &Value, ty: &ResolvedType) -> Option<Binding> {
    if let Value::Type(ty) = value {
        return Some(Binding::Type(data_type(ty)));
    }
    Some(Binding::constant(
        parameter_type(value, ty)?,
        typed_value(value)?,
    ))
}

/// A value typing computed as elaboration holds it.
fn value_of(ty: &DataType, value: Typed) -> Result<Value, &'static str> {
    match value {
        Typed::Int(bits, sign) => Ok(Value::Int(bits, sign)),
        Typed::Real(real) => Ok(Value::Real(real)),
        Typed::Str(bytes) => Ok(Value::Str(bytes)),
        Typed::Array(parts) => {
            let DataType::Array(array) = ty else {
                return Err("an array a constant function gave without an array type");
            };
            let [ArrayDimension::Fixed(range), rest @ ..] = array.dims.as_slice() else {
                return Err("a dynamic array a constant function gave");
            };
            let element = if rest.is_empty() {
                (*array.element).clone()
            } else {
                DataType::Array(ArrayType {
                    element: array.element.clone(),
                    dims: rest.to_vec(),
                })
            };
            let elements = parts
                .into_iter()
                .map(|part| value_of(&element, part))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array {
                left: range.left,
                right: range.right,
                elements,
            })
        }
        Typed::Struct(_) => Err("a struct a constant function gave"),
    }
}

/// Runs the call of the constant function `name` written in the scope of
/// `cx`, and gives its value. What the call, the function or its body get
/// wrong is reported where it stands; a construct of the body elaboration
/// does not read under `typing`.
pub(super) fn call(cx: &mut Context<'_>, node: &SyntaxNode, call: &ast::Call, name: &str) -> Value {
    let scope = cx.scope;
    let name = super::super::simple_name(name);
    let Some((function, declared_in)) = cx.builder.function(cx.design, scope, &name) else {
        let message = if cx.find(&name, None).is_some() {
            format!("`{name}` is a parameter or a loop index variable, not a function")
        } else {
            format!("`{name}` does not name a function declared in this scope")
        };
        cx.report(node, message);
        return Value::Error;
    };
    let design = cx.design;
    let function_node = function.syntax().clone();
    // The arguments are the only text of the call that may stand in
    // another file than the function: an override, written where the
    // module is instantiated.
    let arguments: Vec<TextRange> = call
        .args()
        .map(|args| {
            args.args()
                .filter(|arg| !arg.is_empty())
                .map(|arg| arg.syntax().text_range())
                .collect()
        })
        .unwrap_or_default();
    let builder: &mut Builder = cx.builder;
    let cell = Rc::new(RefCell::new(builder));
    let mut diagnostics = Diagnostics::new();
    let evaluated = {
        let mut site = ScopeView {
            builder: Rc::clone(&cell),
            design,
            scope,
            declared_in: None,
        };
        if declared_in != scope {
            site.declared_in = Some(Rc::new(ScopeView {
                builder: Rc::clone(&cell),
                design,
                scope: declared_in,
                declared_in: None,
            }));
        }
        Evaluator::new(&site, &mut diagnostics).call_function(call, &function, true)
    };
    let builder = Rc::try_unwrap(cell)
        .ok()
        .expect("the scope views are gone")
        .into_inner();
    let site_file = builder.scopes[scope].scope.file;
    let function_file = builder.scopes[declared_in].scope.file;
    let file_of = |range: TextRange| {
        let at_site = function_file != site_file
            && arguments
                .iter()
                .any(|argument| range.start >= argument.start && range.end <= argument.end);
        if at_site {
            site_file
        } else {
            function_file
        }
    };
    builder.ran.push(function_node);
    for diagnostic in diagnostics.errors() {
        builder.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(file_of(diagnostic.range), diagnostic.range),
            diagnostic.message.clone(),
        ));
    }
    for diagnostic in diagnostics.unsupported_constructs() {
        let what = diagnostic
            .message
            .strip_suffix(" is not supported yet")
            .unwrap_or(&diagnostic.message);
        builder.diagnostics.push(
            Diagnostic::error(
                Code::Unsupported,
                loc(file_of(diagnostic.range), diagnostic.range),
                format!("not supported yet in a constant expression: {what}"),
            )
            .in_section(Section::Typing),
        );
    }
    let Some(value) = evaluated.value else {
        if !diagnostics.has_errors() {
            builder.report(
                node,
                site_file,
                format!("the call of `{name}` gave no value"),
            );
        }
        return Value::Error;
    };
    match value_of(&evaluated.ty, value) {
        Ok(value) => value,
        Err(what) => {
            builder.unsupported(
                node,
                site_file,
                Section::Typing,
                &format!("not supported yet in a constant expression: {what}"),
            );
            Value::Error
        }
    }
}
