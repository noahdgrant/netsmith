//! Enums (page 03): their fields and variants, the lookup of an enum by name and of a
//! variant, and the messages of a value that is not one of an enum's variants.
//!
//! - [`run`] lowers every enum's fields (values, never a pin or a part) and each variant's
//!   block, where every field is given once, with `&=` and a constant (03 rule 5).
//! - [`resolve`] finds the enum of `E` in `E::V`: a built-in one (`AssemblyMode`, `PinKind`,
//!   `PartKind`), or one the file defines or imports.
//! - [`variant`] finds `V` in it, or says which variants there are.

use netsmith_syntax::ast::{
    self, EnumMemberKind, ExprKind, Ident, ItemKind, PathSegment, StmtKind,
};

use crate::body::Lower;
use crate::check::{Asts, Cx};
use crate::consts;
use crate::diag::Diagnostic;
use crate::expr;
use crate::ids::{EnumId, VariantId};
use crate::imports::{self, Named};
use crate::ir::{EnumField, Program, RelOp, Ty, Value, Variant};
use crate::relations;
use crate::scope::Scope;
use crate::source::{At, FileId};
use crate::suggest::did_you_mean;
use crate::types;

/// `AssemblyMode::Hnad`: a variant the enum lacks.
pub const NO_VARIANT: &str = "03-no-variant";
/// `.color &= Red`: a variant written without its enum.
pub const BARE_VARIANT: &str = "03-bare-variant";
/// `.assembly &= "hand"`: text (or a number, or a `Bool`) where a variant belongs; also 12's
/// `.kind &= "capacitor"`.
pub const ENUM_VALUE: &str = "03-enum-value";
/// `.color &= Dielectric::X7R`
pub const WRONG_ENUM: &str = "03-wrong-enum";
/// `.color <= Color::Red`
pub const VARIANT_ORDER: &str = "03-variant-order";
/// `X5R { .temp_min &= -55degC }` with a `.temp_max` field.
pub const MISSING_FIELD: &str = "03-missing-field";
/// `X5R { .temp_max &= .other }`
pub const FIELD_CONSTANT: &str = "03-field-constant";
/// `.pin: Pin` in an enum.
pub const FIELD_VALUE: &str = "03-field-value";
/// A variant's block that states something other than one of its fields with `&=` (open
/// question 22: awaiting the owner's wording).
pub const NOT_A_FIELD: &str = "03-not-a-field";
/// A field given twice in one variant (awaiting the owner's wording).
pub const FIELD_TWICE: &str = "03-field-twice";
/// A variant written twice in one enum (awaiting the owner's wording).
pub const VARIANT_TWICE: &str = "03-variant-twice";
/// `Rail::Pos`: the name before `::` is not an enum (awaiting the owner's wording).
pub const NOT_AN_ENUM: &str = "03-not-an-enum";
/// A single variant where a set member is stated (awaiting the owner's wording).
pub const SET_VALUE: &str = "03-set-value";

/// Lowers every enum's fields and variants into `Program::enums`.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for index in 0..cx.program.enums.len() {
        let id = EnumId::new(index);
        let Some(item) = cx.enum_item(id) else {
            continue;
        };
        let ItemKind::Enum(e) = &asts.item(item).kind else {
            continue;
        };
        let file = asts.file_of(item);
        fields(cx, file, id, e);
        variants(asts, cx, file, id, e);
    }
}

fn fields(cx: &mut Cx, file: FileId, id: EnumId, e: &ast::EnumDef) {
    let mut out = Vec::new();
    for m in &e.members {
        let EnumMemberKind::Field(d) = &m.kind else {
            continue;
        };
        let mut ty = types::lower_type(cx, file, None, &d.ty);
        if !is_value(&ty) {
            cx.report(Diagnostic::error(
                FIELD_VALUE,
                At::new(file, d.ty.span),
                "an enum's field is a value, not a pin or a part",
            ));
            ty = Ty::Error;
        }
        out.push(EnumField {
            name: d.name.name.clone(),
            ty,
            at: At::new(file, d.name.span),
            doc: m.doc.as_ref().map(|d| d.text.clone()),
        });
    }
    cx.program.enums[id.index()].fields = out;
}

/// Whether a type is a value: a quantity, a `Bool`, a text, a variant, a set of variants or
/// a curve.
fn is_value(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Quantity(_)
            | Ty::Bool
            | Ty::Text
            | Ty::Enum(_)
            | Ty::EnumSet(_)
            | Ty::Curve { .. }
            | Ty::Error
    )
}

fn variants(asts: &Asts, cx: &mut Cx, file: FileId, id: EnumId, e: &ast::EnumDef) {
    let n_fields = cx.program.enum_(id).fields.len();
    let mut lw = Lower {
        asts,
        cx,
        def: None,
        file,
        scope: Scope::new(None),
    };
    let mut out: Vec<Variant> = Vec::new();
    for m in &e.members {
        let EnumMemberKind::Variant { name, block } = &m.kind else {
            continue;
        };
        if out.iter().any(|v| v.name == name.name) {
            let enum_name = lw.cx.program.enum_(id).name.clone();
            lw.cx.report(Diagnostic::error(
                VARIANT_TWICE,
                lw.at(name.span),
                format!("`{}` is already a variant of {enum_name}", name.name),
            ));
            continue;
        }
        let mut values: Vec<Option<Value>> = vec![None; n_fields];
        // The fields the block names, given well or not: one with an error is not missing too.
        let mut named = vec![false; n_fields];
        if let Some(b) = block {
            for stmt in &b.stmts {
                field_value(&mut lw, id, name, stmt, &mut values, &mut named);
            }
        }
        let program = &lw.cx.program;
        let missing: Vec<String> = program
            .enum_(id)
            .fields
            .iter()
            .zip(&named)
            .filter(|(f, n)| !**n && !matches!(f.ty, Ty::Error))
            .map(|(f, _)| f.name.clone())
            .collect();
        let enum_name = program.enum_(id).name.clone();
        for field in missing {
            lw.cx.report(Diagnostic::error(
                MISSING_FIELD,
                lw.at(name.span),
                format!(
                    "`{enum_name}::{}` gives no `.{field}`; every variant gives every field",
                    name.name
                ),
            ));
        }
        out.push(Variant {
            name: name.name.clone(),
            at: lw.at(name.span),
            doc: m.doc.as_ref().map(|d| d.text.clone()),
            values,
        });
    }
    lw.cx.program.enums[id.index()].variants = out;
}

/// One statement of a variant's block: `.temp_min &= -55degC`, a field given a constant.
fn field_value(
    lw: &mut Lower<'_>,
    id: EnumId,
    variant: &Ident,
    stmt: &ast::Stmt,
    values: &mut [Option<Value>],
    named: &mut [bool],
) {
    let enum_name = lw.cx.program.enum_(id).name.clone();
    let not_a_field = |lw: &mut Lower<'_>, at: At, what: &str| {
        let message = format!(
            "`{enum_name}::{}` states {what}; a variant gives only its enum's fields, with &=",
            variant.name
        );
        lw.cx.report(Diagnostic::error(NOT_A_FIELD, at, message));
    };
    let StmtKind::Relation(r) = &stmt.kind else {
        if !matches!(stmt.kind, StmtKind::Error) {
            not_a_field(lw, lw.at(stmt.span), "something other than a field");
        }
        return;
    };
    let field = match &r.left.kind {
        ExprKind::Path(p) if p.dotted && p.segments.len() == 1 => match &p.segments[0] {
            PathSegment::Member(n) => lw
                .cx
                .program
                .enum_(id)
                .fields
                .iter()
                .position(|f| f.name == n.name),
            PathSegment::Index(_) => None,
        },
        _ => None,
    };
    let left = lw.cx.sources.snippet(lw.at(r.left.span)).trim().to_string();
    let Some(field) = field else {
        not_a_field(
            lw,
            lw.at(r.left.span),
            &format!("`{left}`, which is not a field"),
        );
        return;
    };
    let twice = std::mem::replace(&mut named[field], true);
    if r.op != RelOp::Narrow {
        not_a_field(
            lw,
            lw.at(r.op_span),
            &format!("`{left}` with {}", r.op.spelling()),
        );
        return;
    }
    if twice {
        lw.cx.report(Diagnostic::error(
            FIELD_TWICE,
            lw.at(r.left.span),
            format!(
                "`{enum_name}::{}` gives `{left}` twice; a variant gives each field once",
                variant.name
            ),
        ));
        return;
    }
    let constant = match consts::eval(&r.right) {
        Err(e) => {
            lw.cx
                .report(Diagnostic::error(e.rule, lw.at(e.span), e.message));
            return;
        }
        Ok(Some(_)) => true,
        Ok(None) => is_variant(&r.right),
    };
    if !constant {
        lw.cx.report(Diagnostic::error(
            FIELD_CONSTANT,
            lw.at(r.right.span),
            "a variant's field is a constant",
        ));
        return;
    }
    let ty = lw.cx.program.enum_(id).fields[field].ty.clone();
    let value = expr::lower_expr_for(lw, &r.right, Some(&ty));
    if !relations::agree(lw, &left, &ty, &value, RelOp::Narrow) {
        return;
    }
    if let crate::ir::TExprKind::Const(v) = value.kind {
        values[field] = Some(v);
    }
}

/// Whether an expression is a variant or a set of variants, as written.
fn is_variant(e: &ast::Expr) -> bool {
    match &e.kind {
        ExprKind::Variant { .. } | ExprKind::VariantSet { .. } => true,
        ExprKind::Paren(inner) => is_variant(inner),
        _ => false,
    }
}

/// The built-in enum of a name: `AssemblyMode`, `PinKind`, `PartKind`.
pub(crate) fn builtin(program: &Program, name: &str) -> Option<EnumId> {
    let b = &program.builtins;
    match name {
        "AssemblyMode" => b.assembly_mode,
        "PinKind" => b.pin_kind,
        "PartKind" => b.part_kind,
        _ => None,
    }
}

/// The enum `name` stands for in `file`: a built-in one, or one the file defines or imports.
/// `None` (with its error reported, once) when it is none.
pub(crate) fn resolve(cx: &mut Cx, file: FileId, name: &Ident) -> Option<EnumId> {
    if let Some(e) = builtin(&cx.program, &name.name) {
        return Some(e);
    }
    match imports::resolve_name(cx, file, name) {
        Some(Named::Enum(e)) => Some(e),
        Some(_) => {
            cx.report(Diagnostic::error(
                NOT_AN_ENUM,
                At::new(file, name.span),
                format!(
                    "`{0}` is not an enum; a variant is written `Enum::Variant`",
                    name.name
                ),
            ));
            None
        }
        None => None,
    }
}

/// The variant `name` of `e`, or its error (with "did you mean") reported.
pub(crate) fn variant(cx: &mut Cx, file: FileId, e: EnumId, name: &Ident) -> Option<VariantId> {
    let en = cx.program.enum_(e);
    if let Some(v) = en.variant_named(&name.name) {
        return Some(v);
    }
    let names: Vec<&str> = en.variants.iter().map(|v| v.name.as_str()).collect();
    let near = did_you_mean(&name.name, names.iter().copied())
        .map(|n| format!("; did you mean `{n}`?"))
        .unwrap_or_default();
    let message = if names.is_empty() {
        format!(
            "{} has no variant `{}`; it has no variants",
            en.name, name.name
        )
    } else {
        format!(
            "{} has no variant `{}`; its variants are {}{near}",
            en.name,
            name.name,
            words(&names)
        )
    };
    cx.report(Diagnostic::error(
        NO_VARIANT,
        At::new(file, name.span),
        message,
    ));
    None
}

/// `A`, `A and B`, `A, B and C`.
pub(crate) fn words(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The variant a text most likely means: one of the same name in any case, or the nearest,
/// or the first.
pub(crate) fn suggest(program: &Program, e: EnumId, text: &str) -> Option<String> {
    let en = program.enum_(e);
    let norm = |s: &str| s.replace(['_', '-', ' '], "").to_lowercase();
    if let Some(v) = en.variants.iter().find(|v| norm(&v.name) == norm(text)) {
        return Some(v.name.clone());
    }
    let lower: Vec<String> = en.variants.iter().map(|v| v.name.to_lowercase()).collect();
    if let Some(n) = did_you_mean(&text.to_lowercase(), lower.iter().map(String::as_str)) {
        let i = lower.iter().position(|l| l == n)?;
        return Some(en.variants[i].name.clone());
    }
    en.variants.first().map(|v| v.name.clone())
}
