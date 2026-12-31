use iapyx_syntax::{
    Parse,
    SyntaxKind::{DELAY, DELAY_CONTROL, MODULE_DECL},
    SyntaxNode,
};

/// The one-based line and character column of the first `needle` in `source`.
pub(super) fn position(source: &str, needle: &str) -> (u32, u32) {
    let offset = source.find(needle).expect("the needle is in the source");
    let before = &source[..offset];
    let line = before.matches('\n').count() as u32 + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() as u32 + 1;
    (line, column)
}

/// The depth of the deepest node, walked iteratively so the check itself
/// cannot overflow the stack.
pub(super) fn tree_depth(root: &SyntaxNode) -> usize {
    let mut stack = vec![root.children()];
    let mut deepest = 1;
    while let Some(top) = stack.last_mut() {
        match top.next() {
            Some(child) => {
                stack.push(child.children());
                deepest = deepest.max(stack.len());
            }
            None => {
                stack.pop();
            }
        }
    }
    deepest
}

/// Parses `source` on a 1 MiB thread and asserts a diagnostic about nesting,
/// an exact round trip, a bounded tree and that the following module still
/// parses. The `Parse` is dropped on that thread, which is where an unbounded
/// tree aborts the process.
pub(super) fn assert_nesting_reported(parse: fn(&str) -> Parse, source: String) {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let parsed = parse(&source);
            assert!(!parsed.is_ok());
            assert!(parsed.diagnostics()[0].message.contains("too deeply"));
            assert_eq!(parsed.syntax().text(), source);
            assert!(tree_depth(&parsed.syntax()) < 2_000);
            let modules = parsed.syntax().child_nodes(MODULE_DECL).count();
            assert_eq!(modules, 2, "the module after the deep construct parses");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Delay and delay-control text in descendant order, including clocking skews.
pub(super) fn delays(parsed: &Parse) -> Vec<String> {
    parsed
        .syntax()
        .descendants()
        .filter(|node| matches!(node.kind(), DELAY | DELAY_CONTROL))
        .map(|node| node.text().to_string())
        .collect()
}
