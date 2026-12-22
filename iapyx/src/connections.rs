//! What each connection of an instantiation reaches in the element it
//! instantiates (IEEE 1800-2017 §23.3.2), read once for name resolution
//! and for elaboration: which port a connection reaches, and the four ways
//! the connection list of an instantiation is refused, are decided here.
//! What each layer does with a connection, resolving its actual or lowering
//! it, stays in the layer.

use iapyx_syntax::ast;

/// What a connection of an instantiation reaches in the element it
/// instantiates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    /// The port at this position of the header (§23.3.2.1).
    Port(usize),
    /// The wildcard `.*`, which connects each named port no connection
    /// that connects reaches (§23.3.2.4).
    Wildcard,
}

/// Why a connection of an instantiation is refused (IEEE 1800 §23.3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Positional and named port connections shall not be mixed in one
    /// instantiation. Every connection written in the other form than the
    /// first is refused; the first of them is the one to report.
    Mixed,
    /// The element declares no port of the name the connection writes.
    Unnamed,
    /// An ordered connection past the last position of the header, at its
    /// ordinal among the ordered connections.
    PastLast(usize),
    /// A connection that connects reaches the port already.
    Twice,
}

/// One connection of an instantiation and what it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Matched {
    pub connection: ast::PortConnection,
    /// What the connection reaches by its form: the port at its position
    /// or of its name, or `.*`. A mixed connection and a second one to a
    /// port name the port they would reach; a connection to a name the
    /// element does not declare, past the last port, or whose name the
    /// parser did not read, reaches nothing.
    pub target: Option<Reached>,
    /// Why the connection is refused; `None` when it connects.
    pub refusal: Option<Refusal>,
}

/// The `.*` connection of an instantiation and the ports it connects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wildcard {
    pub connection: ast::PortConnection,
    /// The positions of the named ports no connection that connects
    /// reaches.
    pub ports: Vec<usize>,
}

/// The connections of an instantiation matched to the ports of its
/// element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Matches {
    /// Each connection, in order, with what it reaches.
    pub connections: Vec<Matched>,
    /// The `.*` connection when one is written and connects.
    pub wildcard: Option<Wildcard>,
}

impl Matches {
    /// The first connection written in the other form than the first one,
    /// the connection an instantiation that mixes positional and named
    /// connections reports (§23.3.2).
    pub(crate) fn mixing(&self) -> Option<&Matched> {
        self.connections
            .iter()
            .find(|matched| matched.refusal == Some(Refusal::Mixed))
    }
}

/// Matches the connections of an instantiation to the ports of the element
/// it instantiates (IEEE 1800 §23.3.2). `ports` holds, by position in the
/// header, the name an instance connects a port by, or `None` for a
/// position whose port has no name and connects by position alone. A name
/// a connection writes and the name of a port are the same port when
/// `same_name(written, port)` says so: each caller keys the names as it
/// does. The result is data; the wording and the position of each refusal
/// are the caller's.
pub(crate) fn match_connections(
    connections: &ast::PortConnections,
    ports: &[Option<&str>],
    same_name: impl Fn(&str, &str) -> bool,
) -> Matches {
    let mut matched = Vec::new();
    let mut reached = vec![false; ports.len()];
    // Whether the connections are by name; positional and named
    // connections are not mixed in one instantiation (§23.3.2).
    let mut by_name: Option<bool> = None;
    let mut ordered = 0;
    let mut wildcard = None;
    for connection in connections.connections() {
        let named = connection.is_named();
        let mixed = by_name.is_some_and(|first| first != named);
        by_name.get_or_insert(named);
        // The port an ordered connection reaches is the one at its
        // position in the header (§23.3.2.1).
        let by_form = if connection.is_wildcard() {
            Some(Reached::Wildcard)
        } else if named {
            let Some(written) = connection.name() else {
                matched.push(Matched {
                    connection,
                    target: None,
                    refusal: None,
                });
                continue;
            };
            ports
                .iter()
                .position(|port| port.is_some_and(|port| same_name(written, port)))
                .map(Reached::Port)
        } else {
            let index = ordered;
            ordered += 1;
            Some(Reached::Port(index))
        };
        let (target, refusal) = match by_form {
            Some(Reached::Port(index)) if index >= ports.len() => (
                None,
                Some(if mixed {
                    Refusal::Mixed
                } else {
                    Refusal::PastLast(index)
                }),
            ),
            _ if mixed => (by_form, Some(Refusal::Mixed)),
            None => (None, Some(Refusal::Unnamed)),
            Some(Reached::Port(index)) if reached[index] => (by_form, Some(Refusal::Twice)),
            _ => (by_form, None),
        };
        if refusal.is_none() {
            match target {
                Some(Reached::Port(index)) => reached[index] = true,
                Some(Reached::Wildcard) => wildcard = Some(connection.clone()),
                None => {}
            }
        }
        matched.push(Matched {
            connection,
            target,
            refusal,
        });
    }
    let wildcard = wildcard.map(|connection| Wildcard {
        connection,
        ports: ports
            .iter()
            .enumerate()
            .filter_map(|(index, name)| name.filter(|_| !reached[index]).map(|_| index))
            .collect(),
    });
    Matches {
        connections: matched,
        wildcard,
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
        match_connections(&list, ports, |written, port| written == port)
    }

    /// What one connection reaches and why it is refused.
    type Read = (Option<Reached>, Option<Refusal>);
    /// What a list of connections comes to: each connection, then the
    /// ports `.*` connects, `None` when no `.*` is written or none connects.
    type Verdict = (Vec<Read>, Option<Vec<usize>>);

    fn verdict(matches: &Matches) -> Verdict {
        (
            matches
                .connections
                .iter()
                .map(|matched| (matched.target, matched.refusal))
                .collect(),
            matches
                .wildcard
                .as_ref()
                .map(|wildcard| wildcard.ports.clone()),
        )
    }

    /// What connections that connect reach, in order.
    fn connects(reached: Vec<Reached>) -> Vec<Read> {
        reached
            .into_iter()
            .map(|reached| (Some(reached), None))
            .collect()
    }

    #[test]
    fn each_form_of_connections_reaches_its_ports_or_is_refused() {
        use Refusal::{Mixed, PastLast, Twice, Unnamed};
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
                "p, .b(q), .y(r)",
                (
                    vec![
                        (Some(a), None),
                        (Some(b), Some(Mixed)),
                        (Some(y), Some(Mixed)),
                    ],
                    None,
                ),
            ),
            (
                ".*, p",
                (vec![(Some(star), None), (Some(a), Some(Mixed))], all()),
            ),
            (
                "p, .*",
                (vec![(Some(a), None), (Some(star), Some(Mixed))], None),
            ),
            (
                ".a(p), q, r",
                (
                    vec![
                        (Some(a), None),
                        (Some(a), Some(Mixed)),
                        (Some(b), Some(Mixed)),
                    ],
                    None,
                ),
            ),
            (
                "p, .a(q), .y(r)",
                (
                    vec![
                        (Some(a), None),
                        (Some(a), Some(Mixed)),
                        (Some(y), Some(Mixed)),
                    ],
                    None,
                ),
            ),
            (
                ".a(p), .a(q), .y(r)",
                (
                    vec![(Some(a), None), (Some(a), Some(Twice)), (Some(y), None)],
                    None,
                ),
            ),
            (
                ".a(p), .c(q), .y(r)",
                (
                    vec![(Some(a), None), (None, Some(Unnamed)), (Some(y), None)],
                    None,
                ),
            ),
            (
                "p, q, r, p",
                (
                    vec![
                        (Some(a), None),
                        (Some(b), None),
                        (Some(y), None),
                        (None, Some(PastLast(3))),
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
    fn a_port_without_a_name_connects_by_position_alone() {
        let ports = [None, Some("b")];
        assert_eq!(
            verdict(&matched(&ports, "x, y")),
            (
                vec![
                    (Some(Reached::Port(0)), None),
                    (Some(Reached::Port(1)), None)
                ],
                None
            )
        );
        assert_eq!(
            verdict(&matched(&ports, ".*")),
            (vec![(Some(Reached::Wildcard), None)], Some(vec![1]))
        );
        assert_eq!(
            matched(&ports, ".x(y)").connections[0].refusal,
            Some(Refusal::Unnamed)
        );
    }

    #[test]
    fn names_are_compared_as_the_caller_keys_them() {
        let source =
            "module leaf(input logic A); endmodule\nmodule top; leaf u(.a(x)); endmodule\n";
        let parsed = iapyx_syntax::parse_systemverilog(source);
        let instance = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == INSTANCE)
            .expect("the instance");
        let list = ast::Instance::from_syntax(instance)
            .connections()
            .expect("the connections");
        let ports = [Some("A")];
        let exact = match_connections(&list, &ports, |written, port| written == port);
        assert_eq!(exact.connections[0].refusal, Some(Refusal::Unnamed));
        let keyed = match_connections(&list, &ports, |written, port| {
            written.eq_ignore_ascii_case(port)
        });
        assert_eq!(keyed.connections[0].target, Some(Reached::Port(0)));
        assert_eq!(keyed.connections[0].refusal, None);
    }
}
