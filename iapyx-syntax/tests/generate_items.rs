//! A module item inside a generate block, a generate region or directly
//! under a construct reads through the typed view as the item it is
//! (A.4.2 `generate_item`, whose last alternative is `module_or_generate_item`).

use iapyx_syntax::ast::{
    self, AstNode, GenerateCase, GenerateFor, GenerateIf, GenerateItem, GenerateKind, Item,
};
use iapyx_syntax::parse_systemverilog;
use iapyx_syntax::SyntaxKind::{self, *};

fn collect(kind: GenerateKind, out: &mut Vec<SyntaxKind>) {
    match kind {
        GenerateKind::Block(block) => block.items().for_each(|item| collect(item.kind(), out)),
        GenerateKind::If(generate) => [generate.then_item(), generate.else_item()]
            .into_iter()
            .flatten()
            .for_each(|item| collect(item.kind(), out)),
        GenerateKind::Case(generate) => generate
            .arms()
            .filter_map(|arm| arm.child_node(GENERATE_ITEM))
            .for_each(|node| collect(GenerateItem::from_syntax(node).kind(), out)),
        GenerateKind::For(generate) => {
            if let Some(body) = generate.body() {
                if body.kind() == GENERATE_BLOCK {
                    collect(
                        GenerateKind::Block(ast::GenerateBlock::from_syntax(body)),
                        out,
                    );
                } else {
                    collect(GenerateItem::from_syntax(body).kind(), out);
                }
            }
        }
        GenerateKind::Item(item) => out.push(item.kind()),
        GenerateKind::CheckerItem(_) => {}
    }
}

#[test]
fn an_item_inside_a_generate_construct_reads_as_the_item_it_is() {
    let parsed = parse_systemverilog(
        "module top;\n\
         if (1) begin : b wire w; sub u(); assign w = 1; parameter P = 2; end\n\
         generate wire v; sub2 u2(); endgenerate\n\
         for (genvar i = 0; i < 1; i = i + 1) sub3 u3();\n\
         endmodule\n",
    );
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let mut found = Vec::new();
    for item in module.items() {
        match item {
            Item::Generate(region) => region
                .items()
                .for_each(|item| collect(item.kind(), &mut found)),
            Item::GenerateConstruct(node) => collect(
                match node.kind() {
                    GENERATE_IF => GenerateKind::If(GenerateIf::from_syntax(node)),
                    GENERATE_CASE => GenerateKind::Case(GenerateCase::from_syntax(node)),
                    _ => GenerateKind::For(GenerateFor::from_syntax(node)),
                },
                &mut found,
            ),
            _ => {}
        }
    }
    assert_eq!(
        found,
        [
            NET_DECL,
            INSTANTIATION,
            CONT_ASSIGN,
            PARAM_DECL,
            NET_DECL,
            INSTANTIATION,
            INSTANTIATION
        ]
    );
}
