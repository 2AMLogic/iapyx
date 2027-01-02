//! What each connection of an instantiation reaches in the element it
//! instantiates (IEEE 1800-2017 §23.3.2), read once for name resolution
//! and for elaboration: which port a connection reaches, and the five ways
//! the connection list of an instantiation is refused, are decided here.
//! What each layer does with a connection, resolving its actual or lowering
//! it, stays in the layer.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast;

/// Where the connection points by its spelling, independently of whether
/// it mixes forms or repeats a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    Port(usize),
    Wildcard,
    UnknownName,
    PastLast(usize),
    /// A named connection for which the parser could not read a name.
    MissingName,
}

/// The primary diagnostic for a connection refused during elaboration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Mixed,
    Unnamed,
    PastLast,
    Twice,
    /// A `.*` after the first of its list: "The .* token shall appear at
    /// most once in a list of port connections" (IEEE 1800-2017 Annex A,
    /// footnote 29, on `list_of_port_connections` and
    /// `list_of_checker_port_connections`; §23.3.2.4).
    WildcardAgain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Matched {
    pub connection: ast::PortConnection,
    pub target: Reached,
    pub mixed: bool,
    /// A repeated written name, including one absent from the header.
    pub repeated_name: bool,
    /// A `.*` written after another `.*` of the list.
    pub repeated_wildcard: bool,
}

impl Matched {
    pub(crate) fn refusal(&self) -> Option<Refusal> {
        if self.mixed {
            return Some(Refusal::Mixed);
        }
        match self.target {
            Reached::UnknownName => Some(Refusal::Unnamed),
            Reached::PastLast(_) => Some(Refusal::PastLast),
            _ if self.repeated_name => Some(Refusal::Twice),
            _ if self.repeated_wildcard => Some(Refusal::WildcardAgain),
            _ => None,
        }
    }
}

/// The first written wildcard, the one a list may write (Annex A, footnote
/// 29), and the named ports without an explicit name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wildcard {
    pub index: usize,
    pub ports: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Matches {
    pub connections: Vec<Matched>,
    pub wildcard: Option<Wildcard>,
    /// The actual used to resolve each port, indexed by header position.
    pub by_port: Vec<Option<usize>>,
}

impl Matches {
    pub(crate) fn mixing(&self) -> Option<&Matched> {
        self.connections.iter().find(|matched| matched.mixed)
    }

    /// Elaboration expands only a wildcard that can connect.
    pub(crate) fn connecting_wildcard(&self) -> Option<&Wildcard> {
        self.wildcard
            .as_ref()
            .filter(|wildcard| !self.connections[wildcard.index].mixed)
    }
}

/// Match the instance against the optional external name of each port in
/// header order (§23.3.2). The caller supplies the header names already
/// keyed and the corresponding key function for names in the actual list.
pub(crate) fn match_connections(
    connections: &ast::PortConnections,
    ports: &[Option<&str>],
    name_key: impl Fn(&str) -> &str,
) -> Matches {
    let mut positions = HashMap::new();
    for (index, port) in ports.iter().enumerate() {
        if let Some(name) = port {
            positions.entry(*name).or_insert(index);
        }
    }

    let mut matched = Vec::new();
    let mut seen_names = HashSet::new();
    let mut by_port = vec![None; ports.len()];
    let mut by_name = None;
    let mut wildcard = None;
    for (index, connection) in connections.connections().enumerate() {
        let named = connection.is_named();
        let mixed = *by_name.get_or_insert(named) != named;
        let mut repeated_name = false;
        let mut repeated_wildcard = false;
        let target = if connection.is_wildcard() {
            // The first `.*` is the one that connects; a later one is
            // refused and connects nothing.
            repeated_wildcard = wildcard.is_some();
            wildcard.get_or_insert(index);
            Reached::Wildcard
        } else if let Some(written) = connection.name() {
            let name = name_key(written);
            repeated_name = !seen_names.insert(name.to_owned());
            match positions.get(name) {
                Some(&port) => {
                    // Name resolution recovers the first explicit named actual
                    // even in a mixed list, ahead of a positional candidate.
                    if !repeated_name {
                        by_port[port] = Some(index);
                    }
                    Reached::Port(port)
                }
                None => Reached::UnknownName,
            }
        } else if named {
            Reached::MissingName
        } else if index < ports.len() {
            // Ordered recovery uses the source ordinal, including named entries.
            by_port[index].get_or_insert(index);
            Reached::Port(index)
        } else {
            Reached::PastLast(index)
        };
        matched.push(Matched {
            connection,
            target,
            mixed,
            repeated_name,
            repeated_wildcard,
        });
    }

    let wildcard = wildcard.map(|index| {
        let mut implicit = Vec::new();
        for (port, name) in ports.iter().enumerate() {
            // A name reaches its first slot. A wildcard connects every
            // remaining named slot, including repeated references in a
            // non-ANSI list (§23.2.2.1, §23.3.2.4).
            if name.is_some() && !by_port[port].is_some_and(|i| matched[i].connection.is_named()) {
                implicit.push(port);
                // A refused positional actual cannot displace an accepted .*.
                if !matched[index].mixed || by_port[port].is_none() {
                    by_port[port] = Some(index);
                }
            }
        }
        Wildcard {
            index,
            ports: implicit,
        }
    });
    Matches {
        connections: matched,
        wildcard,
        by_port,
    }
}

#[cfg(test)]
mod tests {
    use iapyx_syntax::ast::{self, AstNode};
    use iapyx_syntax::SyntaxKind::INSTANCE;

    use super::{match_connections, Matches, Reached, Refusal};

    /// The connections of the one instance of a program whose definition
    /// has the ports `ports`, in the order of its header, matched to them.
    fn matched(ports: &[Option<&str>], connections: &str) -> Matches {
        let header: Vec<&str> = ports.iter().map(|port| port.unwrap_or("")).collect();
        let source = format!(
            "module leaf({}); endmodule\nmodule top; leaf u({connections}); endmodule\n",
            header.join(", ")
        );
        let parsed = iapyx_syntax::parse_systemverilog(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let instance = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == INSTANCE)
            .expect("the instance");
        let list = ast::Instance::from_syntax(instance)
            .connections()
            .expect("the connections");
        match_connections(&list, ports, |written| written)
    }

    /// What one connection reaches and why it is refused.
    type Read = (Reached, Option<Refusal>);
    /// What a list of connections comes to: each connection, then the
    /// ports `.*` connects, `None` when no `.*` is written or none connects.
    type Verdict = (Vec<Read>, Option<Vec<usize>>);

    fn verdict(matches: &Matches) -> Verdict {
        (
            matches
                .connections
                .iter()
                .map(|matched| (matched.target, matched.refusal()))
                .collect(),
            matches
                .connecting_wildcard()
                .map(|wildcard| wildcard.ports.clone()),
        )
    }

    /// What connections that connect reach, in order.
    fn connects(reached: Vec<Reached>) -> Vec<Read> {
        reached.into_iter().map(|reached| (reached, None)).collect()
    }

    #[test]
    fn each_form_of_connections_reaches_its_ports_or_is_refused() {
        use Refusal::{Mixed, PastLast, Twice, Unnamed, WildcardAgain};
        let (a, b, y) = (Reached::Port(0), Reached::Port(1), Reached::Port(2));
        let star = Reached::Wildcard;
        let ports = [Some("a"), Some("b"), Some("y")];
        let all = || Some(vec![0, 1, 2]);
        for (written, expected) in [
            ("p, q, r", (connects(vec![a, b, y]), None)),
            ("p, , r", (connects(vec![a, b, y]), None)),
            ("", (vec![], None)),
            (".a(p), .b(q), .y(r)", (connects(vec![a, b, y]), None)),
            (".a, .b, .y", (connects(vec![a, b, y]), None)),
            (".a(p), .b(), .y(r)", (connects(vec![a, b, y]), None)),
            (".*", (connects(vec![star]), all())),
            (".*, .a(p)", (connects(vec![star, a]), Some(vec![1, 2]))),
            (".a(p), .*", (connects(vec![a, star]), Some(vec![1, 2]))),
            (
                ".*, .*",
                (vec![(star, None), (star, Some(WildcardAgain))], all()),
            ),
            (
                ".*, .a(p), .*",
                (
                    vec![(star, None), (a, None), (star, Some(WildcardAgain))],
                    Some(vec![1, 2]),
                ),
            ),
            (
                ".*, .*, .*",
                (
                    vec![
                        (star, None),
                        (star, Some(WildcardAgain)),
                        (star, Some(WildcardAgain)),
                    ],
                    all(),
                ),
            ),
            (
                ".*, p, .*",
                (
                    vec![(star, None), (b, Some(Mixed)), (star, Some(WildcardAgain))],
                    all(),
                ),
            ),
            (
                "p, .*, .*",
                (
                    vec![(a, None), (star, Some(Mixed)), (star, Some(Mixed))],
                    None,
                ),
            ),
            (
                "p, .b(q), .y(r)",
                (vec![(a, None), (b, Some(Mixed)), (y, Some(Mixed))], None),
            ),
            (".*, p", (vec![(star, None), (b, Some(Mixed))], all())),
            ("p, .*", (vec![(a, None), (star, Some(Mixed))], None)),
            (
                ".a(p), q, r",
                (vec![(a, None), (b, Some(Mixed)), (y, Some(Mixed))], None),
            ),
            (
                "p, .a(q), .y(r)",
                (vec![(a, None), (a, Some(Mixed)), (y, Some(Mixed))], None),
            ),
            (
                ".a(p), .a(q), .y(r)",
                (vec![(a, None), (a, Some(Twice)), (y, None)], None),
            ),
            (
                ".a(p), .c(q), .y(r)",
                (
                    vec![(a, None), (Reached::UnknownName, Some(Unnamed)), (y, None)],
                    None,
                ),
            ),
            (
                "p, q, r, p",
                (
                    vec![
                        (a, None),
                        (b, None),
                        (y, None),
                        (Reached::PastLast(3), Some(PastLast)),
                    ],
                    None,
                ),
            ),
        ] {
            let matches = matched(&ports, written);
            assert_eq!(verdict(&matches), expected, "{written}");
            let mixed = expected.0.iter().any(|read| read.1 == Some(Mixed));
            assert_eq!(matches.mixing().is_some(), mixed, "{written}");
        }
    }

    #[test]
    fn the_first_wildcard_of_a_list_is_the_one_that_connects() {
        let ports = [Some("a"), Some("b"), Some("y")];
        for (written, first, by_port) in [
            (".*, .*", 0, [Some(0), Some(0), Some(0)]),
            (".*, .a(p), .*", 0, [Some(1), Some(0), Some(0)]),
            (".a(p), .*, .b(q), .*", 1, [Some(0), Some(2), Some(1)]),
        ] {
            let matches = matched(&ports, written);
            let wildcard = matches.wildcard.as_ref().expect("the wildcard");
            assert_eq!(wildcard.index, first, "{written}");
            assert_eq!(matches.by_port, by_port, "{written}");
            let repeated: Vec<bool> = matches
                .connections
                .iter()
                .map(|matched| matched.repeated_wildcard)
                .collect();
            let expected: Vec<bool> = matches
                .connections
                .iter()
                .enumerate()
                .map(|(index, matched)| matched.target == Reached::Wildcard && index != first)
                .collect();
            assert_eq!(repeated, expected, "{written}");
        }
    }

    #[test]
    fn a_wildcard_fills_the_remaining_positions_of_a_repeated_port_name() {
        let ports = [Some("a"), Some("y"), Some("a")];
        for (written, by_port) in [
            (".a(p)", [Some(0), None, None]),
            (".*", [Some(0), Some(0), Some(0)]),
            (".*, .a(p)", [Some(1), Some(0), Some(0)]),
            (".a(), .*", [Some(0), Some(1), Some(1)]),
        ] {
            assert_eq!(matched(&ports, written).by_port, by_port, "{written}");
        }
        let twice = matched(&ports, ".a(p), .a(q)");
        assert_eq!(twice.connections[1].refusal(), Some(Refusal::Twice));
    }

    #[test]
    fn a_port_without_a_name_connects_by_position_alone() {
        let ports = [None, Some("b")];
        assert_eq!(
            verdict(&matched(&ports, "x, y")),
            (
                vec![(Reached::Port(0), None), (Reached::Port(1), None)],
                None
            )
        );
        assert_eq!(
            verdict(&matched(&ports, ".*")),
            (vec![(Reached::Wildcard, None)], Some(vec![1]))
        );
        assert_eq!(
            matched(&ports, ".x(y)").connections[0].refusal(),
            Some(Refusal::Unnamed)
        );
    }

    #[test]
    fn names_are_compared_as_the_caller_keys_them() {
        let source =
            "module leaf(input logic a); endmodule\nmodule top; leaf u(.\\a (x)); endmodule\n";
        let parsed = iapyx_syntax::parse_systemverilog(source);
        let instance = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == INSTANCE)
            .expect("the instance");
        let list = ast::Instance::from_syntax(instance)
            .connections()
            .expect("the connections");
        let ports = [Some("a")];
        let exact = match_connections(&list, &ports, |written| written);
        assert_eq!(exact.connections[0].refusal(), Some(Refusal::Unnamed));
        let keyed = match_connections(&list, &ports, crate::typing::scope::identifier_key);
        assert_eq!(keyed.connections[0].target, Reached::Port(0));
        assert_eq!(keyed.connections[0].refusal(), None);
    }
}
