//! A member's type (pages 01, 02, 03, 04, 05, 07, 07b, 11).
//!
//! ```text
//! type      := [count "x"] curve modifier*
//! count     := an expression to the level of ranges: 4, 1..8, .width
//! curve     := base ["over" base]
//! base      := "{" Name "}"                       a set of variants
//!            | "Pin" [kind] pin_fact*             kind: power, input, ...
//!            | unit ("*" | "/") unit ...          a unit expression, V/s, m^2
//!            | Name ["<" type, ... ">"]           a named type
//!            | path                               an offer: .u.gpio
//! modifier  := "own" | "optional"
//! ```

use super::{Parser, Prec};
use crate::ast::{Expr, ExprKind, PinFact, PinKind, Type, TypeKind, UnitExpr, UnitFactor};
use crate::token::TokenKind;

impl Parser<'_> {
    /// A type with its modifiers.
    pub(crate) fn ty(&mut self) -> Type {
        let start = self.here();
        let kind = self.type_kind();
        let mut own = None;
        let mut optional = None;
        loop {
            if let Some(span) = self.eat_word("own") {
                if own.is_some() {
                    self.error(span, "`own` is written once");
                }
                own = Some(span);
            } else if let Some(span) = self.eat_word("optional") {
                if optional.is_some() {
                    self.error(span, "`optional` is written once");
                }
                optional = Some(span);
            } else {
                break;
            }
        }
        Type {
            kind,
            own,
            optional,
            span: self.span_from(start),
        }
    }

    /// A type without its modifiers: a group, or a curve or a base type.
    fn type_kind(&mut self) -> TypeKind {
        let count: Option<Expr> = match self.kind() {
            TokenKind::Number(_) | TokenKind::DotDot | TokenKind::LParen | TokenKind::Minus => {
                Some(self.expr_at(Prec::Range))
            }
            TokenKind::Dot => {
                let Some(path) = self.path() else {
                    self.expected("a type");
                    return TypeKind::Error;
                };
                if !self.at_word("x") {
                    return TypeKind::Offer(path);
                }
                let span = path.span;
                Some(Expr {
                    kind: ExprKind::Path(path),
                    span,
                })
            }
            _ => None,
        };
        match count {
            Some(count) => {
                if self.eat_word("x").is_none() {
                    self.expected("`x` and the type of the group's members (`4 x Capacitor`)");
                    return TypeKind::Error;
                }
                let elem_start = self.here();
                let elem = self.curve_type();
                let elem = Type {
                    kind: elem,
                    own: None,
                    optional: None,
                    span: self.span_from(elem_start),
                };
                TypeKind::Group {
                    count: Box::new(count),
                    elem: Box::new(elem),
                }
            }
            None => self.curve_type(),
        }
    }

    /// `base [over base]`
    fn curve_type(&mut self) -> TypeKind {
        let start = self.here();
        let y = self.base_type();
        if self.at_word("over") {
            let y = Type {
                kind: y,
                own: None,
                optional: None,
                span: self.span_from(start),
            };
            self.bump();
            let x_start = self.here();
            let x = self.base_type();
            let x = Type {
                kind: x,
                own: None,
                optional: None,
                span: self.span_from(x_start),
            };
            return TypeKind::Curve {
                y: Box::new(y),
                x: Box::new(x),
            };
        }
        y
    }

    fn base_type(&mut self) -> TypeKind {
        match self.kind() {
            TokenKind::LBrace => {
                self.bump();
                let name = self.expect_ident("the enum of the set (`{SimClass}`)");
                if self.expect(&TokenKind::RBrace, "`}`").is_none() {
                    self.skip_to(&TokenKind::RBrace);
                }
                match name {
                    Some(name) => TypeKind::Set(name),
                    None => TypeKind::Error,
                }
            }
            TokenKind::Ident(word) if word == "Pin" => {
                self.bump();
                self.pin_type()
            }
            TokenKind::Ident(_)
                if matches!(
                    self.nth_kind(1),
                    TokenKind::Star | TokenKind::Slash | TokenKind::Caret
                ) =>
            {
                TypeKind::Unit(self.unit_expr())
            }
            TokenKind::Ident(_) => self.named_type(),
            _ => {
                self.expected("a type");
                TypeKind::Error
            }
        }
    }

    /// `Name`, `Name<Arg, ...>`. A path, `std::parts::passive::Resistor`, is an error with
    /// page 13's message.
    fn named_type(&mut self) -> TypeKind {
        let Some(mut name) = self.ident() else {
            return TypeKind::Error;
        };
        if self.at(&TokenKind::ColonColon) {
            let start = name.span;
            while self.eat(&TokenKind::ColonColon).is_some() {
                match self.ident() {
                    Some(id) => name = id,
                    None => break,
                }
            }
            let member = self.decl_name.clone().unwrap_or_else(|| "x".into());
            self.error(
                self.span_from(start),
                format!("import {0}, then write `.{member}: {0}`", name.name),
            );
        }
        let mut args = Vec::new();
        if self.eat(&TokenKind::Lt).is_some() {
            loop {
                if self.eat(&TokenKind::Gt).is_some() {
                    break;
                }
                args.push(self.ty());
                if self.eat(&TokenKind::Comma).is_none() {
                    if self.expect(&TokenKind::Gt, "`,` or `>`").is_none() {
                        self.skip_to(&TokenKind::Gt);
                    }
                    break;
                }
            }
        }
        TypeKind::Named { name, args }
    }

    /// `Pin`, then an optional kind and the facts of a pin row (page 07, 4.1.7).
    fn pin_type(&mut self) -> TypeKind {
        let kind = match self.kind() {
            TokenKind::Ident(word) => PinKind::from_word(word).map(|k| (k, self.here())),
            _ => None,
        };
        if kind.is_some() {
            self.bump();
        }
        let mut facts = Vec::new();
        while let Some(fact) = self.pin_fact() {
            facts.push(fact);
        }
        TypeKind::Pin { kind, facts }
    }

    /// One of `may_float`, `must_join`, `abs_min V`, `abs_max V`, `from .pin`, if it is next.
    /// A pin row (`tables.rs`) and a `Pin` type both read these.
    pub(crate) fn pin_fact(&mut self) -> Option<PinFact> {
        let TokenKind::Ident(word) = self.kind() else {
            return None;
        };
        Some(match word.as_str() {
            "may_float" => PinFact::MayFloat(self.bump().span),
            "must_join" => PinFact::MustJoin(self.bump().span),
            "abs_min" => {
                self.bump();
                PinFact::AbsMin(self.cell())
            }
            "abs_max" => {
                self.bump();
                PinFact::AbsMax(self.cell())
            }
            "from" => {
                let span = self.bump().span;
                match self.path() {
                    Some(path) => PinFact::From(path),
                    None => {
                        self.error(
                            span,
                            "`from` names the pin the limits are against: `from .vin.neg`",
                        );
                        return None;
                    }
                }
            }
            _ => return None,
        })
    }

    /// `V/s`, `K/W`, `m^2`, `ohm*F`.
    fn unit_expr(&mut self) -> UnitExpr {
        let start = self.here();
        let mut factors = Vec::new();
        let mut divide = false;
        loop {
            let factor_start = self.here();
            let Some(unit) = self.expect_ident("a unit") else {
                break;
            };
            let mut power = 1;
            if self.eat(&TokenKind::Caret).is_some() {
                power = self.unit_power();
            }
            factors.push(UnitFactor {
                divide,
                unit,
                power,
                span: self.span_from(factor_start),
            });
            if self.eat(&TokenKind::Star).is_some() {
                divide = false;
            } else if self.eat(&TokenKind::Slash).is_some() {
                divide = true;
            } else {
                break;
            }
        }
        UnitExpr {
            factors,
            span: self.span_from(start),
        }
    }

    /// The whole power after `^`: `2`, `-1`.
    fn unit_power(&mut self) -> i32 {
        let negative = self.eat(&TokenKind::Minus).is_some();
        if let TokenKind::Number(n) = self.kind()
            && n.unit.is_none()
            && let Ok(value) = n.digits.parse::<i32>()
        {
            self.bump();
            return if negative { -value } else { value };
        }
        self.expected("a whole power (`m^2`)");
        1
    }
}
