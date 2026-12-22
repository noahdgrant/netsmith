//! Items: imports (page 13), definitions (page 06), enums (page 03) and functions (page 11).

use super::Parser;
use crate::ast::{
    Block, Definition, DefinitionKind, Doc, EnumDef, EnumMember, EnumMemberKind, FnDef, Ident,
    Import, Item, ItemKind, Param, Type, TypeKind, TypeParam,
};
use crate::token::TokenKind;

impl Parser<'_> {
    /// An item at the top of a file, with the doc comment before it.
    pub(crate) fn item(&mut self, doc: Option<Doc>) -> Item {
        let start = self.here();
        let word = match self.kind() {
            TokenKind::Ident(w) => w.clone(),
            _ => String::new(),
        };
        let kind = if word == "import" {
            self.import()
        } else if word == "enum" {
            self.enum_def()
        } else if word == "fn" {
            self.fn_def()
        } else if let Some(kind) = DefinitionKind::from_word(&word) {
            self.definition(kind)
        } else {
            if !self.at(&TokenKind::Error) {
                let found = self.kind().describe();
                self.error_here(format!(
                    "expected a definition (part, interface, generic, module, board or system), an enum, a function or an import, found {found}"
                ));
            }
            self.recover_item();
            ItemKind::Error
        };
        Item {
            doc,
            kind,
            span: self.span_from(start),
        }
    }

    /// `import a::b::C` or `import a::b::{C, D}`.
    fn import(&mut self) -> ItemKind {
        let start = self.bump().span;
        let mut segments: Vec<Ident> = Vec::new();
        let mut names = Vec::new();
        let mut braced = false;
        let Some(first) = self.expect_ident("a module after `import`") else {
            self.recover_item();
            return ItemKind::Error;
        };
        segments.push(first);
        while self.eat(&TokenKind::ColonColon).is_some() {
            if self.at(&TokenKind::LBrace) {
                self.bump();
                braced = true;
                loop {
                    self.skip_newlines();
                    if self.eat(&TokenKind::RBrace).is_some() {
                        break;
                    }
                    let Some(name) = self.expect_ident("a name to import") else {
                        self.skip_to(&TokenKind::RBrace);
                        break;
                    };
                    names.push(name);
                    self.skip_newlines();
                    if self.eat(&TokenKind::Comma).is_none() {
                        self.skip_newlines();
                        if self.expect(&TokenKind::RBrace, "`,` or `}`").is_none() {
                            self.skip_to(&TokenKind::RBrace);
                        }
                        break;
                    }
                }
                break;
            }
            match self.expect_ident("a name after `::`") {
                Some(id) => segments.push(id),
                None => break,
            }
        }
        if !braced {
            if segments.len() < 2 {
                self.error(
                    self.span_from(start),
                    "an import names a module and one or more of its names: `import std::parts::passive::Capacitor`",
                );
            } else if let Some(last) = segments.pop() {
                names.push(last);
            }
        }
        ItemKind::Import(Import {
            module: segments,
            names,
            braced,
            span: self.span_from(start),
        })
    }

    /// `kind Name<P: G, ...> provides G, H { ... }`
    fn definition(&mut self, kind: DefinitionKind) -> ItemKind {
        let kind_span = self.bump().span;
        let start = kind_span;
        let Some(name) = self.expect_ident(&format!("the name of the {}", kind.word())) else {
            self.recover_item();
            return ItemKind::Error;
        };
        let params = if self.at(&TokenKind::Lt) {
            self.type_params()
        } else {
            Vec::new()
        };
        let mut provides = Vec::new();
        if self.eat_word("provides").is_some() {
            while let Some(id) = self.expect_ident("a generic after `provides`") {
                provides.push(id);
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` to open the definition's body");
            self.recover_item();
            return ItemKind::Error;
        }
        let body = self.block();
        ItemKind::Definition(Definition {
            kind,
            kind_span,
            name,
            params,
            provides,
            body,
            span: self.span_from(start),
        })
    }

    /// `<Ic: BuckIc, ...>`
    fn type_params(&mut self) -> Vec<TypeParam> {
        self.bump();
        let mut params = Vec::new();
        loop {
            if self.eat(&TokenKind::Gt).is_some() {
                break;
            }
            let start = self.here();
            let Some(name) = self.expect_ident("a type parameter") else {
                self.skip_to(&TokenKind::Gt);
                break;
            };
            if self
                .expect(
                    &TokenKind::Colon,
                    "`:` and the generic the parameter provides (`<Ic: BuckIc>`)",
                )
                .is_none()
            {
                self.skip_to(&TokenKind::Gt);
                break;
            }
            let Some(bound) = self.expect_ident("the generic the parameter provides") else {
                self.skip_to(&TokenKind::Gt);
                break;
            };
            params.push(TypeParam {
                name,
                bound,
                span: self.span_from(start),
            });
            if self.eat(&TokenKind::Comma).is_none() {
                if self.expect(&TokenKind::Gt, "`,` or `>`").is_none() {
                    self.skip_to(&TokenKind::Gt);
                }
                break;
            }
        }
        params
    }

    /// `enum Name { fields and variants }`
    fn enum_def(&mut self) -> ItemKind {
        let start = self.bump().span;
        let Some(name) = self.expect_ident("the name of the enum") else {
            self.recover_item();
            return ItemKind::Error;
        };
        let Some(open) = self.expect(&TokenKind::LBrace, "`{` to open the enum") else {
            self.recover_item();
            return ItemKind::Error;
        };
        let mut members = Vec::new();
        loop {
            // Variants are one per line or separated by `;` (page 03), never by a comma.
            while matches!(
                self.kind(),
                TokenKind::Newline | TokenKind::Semi | TokenKind::Comma
            ) {
                if self.at(&TokenKind::Comma) {
                    let comma = self.here();
                    self.bump();
                    self.error(
                        self.span_from(comma),
                        "variants are separated by a new line or `;`, not `,`",
                    );
                } else {
                    self.bump();
                }
            }
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.error(open, "this `{` is not closed");
                break;
            }
            let doc = self.docs();
            if self.at(&TokenKind::RBrace) || self.at(&TokenKind::Eof) {
                continue;
            }
            let member_start = self.here();
            let kind = if self.at(&TokenKind::Dot) {
                EnumMemberKind::Field(self.decl())
            } else if let Some(variant) = self.ident() {
                let block = if self.at(&TokenKind::LBrace) {
                    Some(self.block())
                } else {
                    None
                };
                EnumMemberKind::Variant {
                    name: variant,
                    block,
                }
            } else {
                self.expected("a variant or a field (`.name: Type`)");
                self.skip_statement();
                EnumMemberKind::Error
            };
            members.push(EnumMember {
                doc,
                kind,
                span: self.span_from(member_start),
            });
            if !matches!(
                self.kind(),
                TokenKind::Newline | TokenKind::Semi | TokenKind::Comma | TokenKind::RBrace
            ) {
                self.end_of_statement();
            }
        }
        ItemKind::Enum(EnumDef {
            name,
            members,
            span: self.span_from(start),
        })
    }

    /// `fn name(a: T, ...): R = expr`
    fn fn_def(&mut self) -> ItemKind {
        let start = self.bump().span;
        let Some(name) = self.expect_ident("the name of the function") else {
            self.recover_item();
            return ItemKind::Error;
        };
        let mut params = Vec::new();
        if self
            .expect(&TokenKind::LParen, "`(` and the arguments")
            .is_some()
        {
            loop {
                if self.eat(&TokenKind::RParen).is_some() {
                    break;
                }
                let param_start = self.here();
                let Some(pname) = self.expect_ident("an argument's name") else {
                    self.skip_to(&TokenKind::RParen);
                    break;
                };
                if self
                    .expect(&TokenKind::Colon, "`:` and the argument's type")
                    .is_none()
                {
                    self.skip_to(&TokenKind::RParen);
                    break;
                }
                let ty = self.ty();
                params.push(Param {
                    name: pname,
                    ty,
                    span: self.span_from(param_start),
                });
                if self.eat(&TokenKind::Comma).is_none() {
                    if self.expect(&TokenKind::RParen, "`,` or `)`").is_none() {
                        self.skip_to(&TokenKind::RParen);
                    }
                    break;
                }
            }
        }
        let ret = if self
            .expect(&TokenKind::Colon, "`:` and the type of the result")
            .is_some()
        {
            self.ty()
        } else {
            Type {
                kind: TypeKind::Error,
                own: None,
                optional: None,
                span: self.here(),
            }
        };
        let body = if self.expect(&TokenKind::Eq, "`=` and the formula").is_some() {
            self.expr()
        } else {
            self.skip_statement();
            self.error_expr()
        };
        ItemKind::Fn(FnDef {
            name,
            params,
            ret,
            body,
            span: self.span_from(start),
        })
    }

    /// An empty block at the current place, for a construct whose block is missing.
    pub(crate) fn empty_block(&self) -> Block {
        Block {
            stmts: Vec::new(),
            span: crate::span::Span::at(self.here().start),
        }
    }
}
