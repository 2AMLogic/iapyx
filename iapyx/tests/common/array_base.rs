//! A typedef of an array of a class named by an `extends` or an
//! `implements` clause. Each clause takes a class type (IEEE 1800-2017
//! §8.13, §8.26.2, A.1.2), and an array of class handles is not one
//! (§7.4). Each form is one way such a clause is written, and reads its
//! program with the typedef `Via` declared as an array or as the scalar
//! typedef that does name the class. Each parameter form is one way a
//! design gives such a typedef, or another type that is no class, to a type
//! parameter of a class header that the `extends` clause of that class
//! names (§8.25). The interface-class cases pair a specialization that
//! gives the parameter an interface class with one that gives it a legal base.

/// One way a clause names the typedef `Via`.
pub struct Form {
    pub name: &'static str,
    /// The program, given the declarations that declare `Via`.
    program: fn(&str) -> String,
    /// The class type `Via` is a typedef of, or of an array of.
    element: &'static str,
    /// The class that type names.
    #[allow(dead_code)] // the differential test compares verdicts, not bases
    pub class: &'static str,
    /// The class the clause gives a base, when `extends` writes it.
    #[allow(dead_code)] // as `class`
    pub derived: Option<&'static str>,
    /// The keyword of the clause and the name it writes, which the clause
    /// is reported at.
    keyword: &'static str,
    path: &'static str,
    /// What the clause does with the class it names.
    verb: &'static str,
    /// Whether `top` reads `d.k`, a member the class `Via` names declares.
    pub reads_member: bool,
}

impl Form {
    /// `Via` declares `dimension`, and names the class when it is empty.
    pub fn typedef(&self, dimension: &str) -> String {
        (self.program)(&format!("typedef {} Via{dimension};", self.element))
    }

    /// `Via` is a second typedef, of a typedef that declares `dimension`.
    pub fn second_typedef(&self, dimension: &str) -> String {
        (self.program)(&format!(
            "typedef {} Arr{dimension}; typedef Arr Via;",
            self.element
        ))
    }

    /// What name resolution reports of `program`, a program of this form
    /// in which `Via` names an array, read as the file `file`: the clause,
    /// at the name it writes, and the member `top` reads through a class
    /// the clause gives no base.
    pub fn reported(&self, file: &str, program: &str) -> Vec<String> {
        let clause = format!("{} {}", self.keyword, self.path);
        let mut reported = vec![format!(
            "{file}:{}: error: `{}` is not a class and cannot be {}",
            position(program, &clause, self.keyword.len() + 1),
            self.path,
            self.verb
        )];
        if self.reads_member {
            reported.push(format!(
                "{file}:{}: error: `d` is a variable and has no member `k` (d.k)",
                position(program, "d.k", 2)
            ));
        }
        reported
    }

    /// The line and the column of the typedef in the clause of `program`,
    /// the last name the clause writes, as a diagnostic prints them.
    #[allow(dead_code)] // the differential test alone reads where a reference reports
    pub fn typedef_at(&self, program: &str) -> String {
        let clause = format!("{} {}", self.keyword, self.path);
        position(program, &clause, clause.len() - "Via".len())
    }
}

/// The line and the column of the character `offset` of `text` in the
/// first line of `program` that writes it.
fn position(program: &str, text: &str, offset: usize) -> String {
    let (index, line) = program
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(text))
        .expect("the text");
    format!(
        "{}:{}",
        index + 1,
        line.find(text).expect("the text") + offset + 1
    )
}

/// The dimension of a fixed-size array, of a queue, of a dynamic array and
/// of an associative array (§7.4, §7.5, §7.8, §7.10).
pub const DIMENSIONS: [&str; 4] = ["[2]", "[$]", "[]", "[int]"];

/// The module that constructs a `D` and reads the member `k` through it.
const READS_MEMBER: &str = "module top; D d = new; int v = d.k; endmodule\n";

/// The clause writes the simple name of the typedef.
const SIMPLE_NAME: Form = Form {
    name: "simple_name",
    program: |typedefs| {
        format!(
            "class K; int k; endclass\n\
             {typedefs}\n\
             class D extends Via; endclass\n\
             {READS_MEMBER}"
        )
    },
    element: "K",
    class: "K",
    keyword: "extends",
    path: "Via",
    verb: "extended",
    derived: Some("D"),
    reads_member: true,
};

/// The typedef is declared in a class and named through it.
const IN_A_CLASS: Form = Form {
    name: "in_a_class",
    program: |typedefs| {
        format!(
            "class K; int k; endclass\n\
             class C; {typedefs} endclass\n\
             class D extends C::Via; endclass\n\
             {READS_MEMBER}"
        )
    },
    element: "K",
    class: "K",
    keyword: "extends",
    path: "C::Via",
    verb: "extended",
    derived: Some("D"),
    reads_member: true,
};

/// The typedef is declared in a package and named through it.
const IN_A_PACKAGE: Form = Form {
    name: "in_a_package",
    program: |typedefs| {
        format!(
            "package p; class K; int k; endclass {typedefs} endpackage\n\
             class D extends p::Via; endclass\n\
             {READS_MEMBER}"
        )
    },
    element: "K",
    class: "K",
    keyword: "extends",
    path: "p::Via",
    verb: "extended",
    derived: Some("D"),
    reads_member: true,
};

/// The typedef is of a specialization of a parameterized class.
const SPECIALIZATION: Form = Form {
    name: "specialization",
    program: |typedefs| {
        format!(
            "class B; int b; endclass\n\
             class Box #(type X = int); X x; int k; endclass\n\
             {typedefs}\n\
             class D extends Via; endclass\n\
             {READS_MEMBER}"
        )
    },
    element: "Box#(B)",
    class: "Box",
    keyword: "extends",
    path: "Via",
    verb: "extended",
    derived: Some("D"),
    reads_member: true,
};

/// A class implements the typedef.
const IMPLEMENTS: Form = Form {
    name: "implements",
    program: |typedefs| {
        format!(
            "interface class IC; endclass\n\
             {typedefs}\n\
             class D implements Via; endclass\n\
             module top; D d = new; endmodule\n"
        )
    },
    element: "IC",
    class: "IC",
    keyword: "implements",
    path: "Via",
    verb: "implemented",
    derived: None,
    reads_member: false,
};

/// An interface class extends the typedef.
const INTERFACE_CLASS_EXTENDS: Form = Form {
    name: "interface_class_extends",
    program: |typedefs| {
        format!(
            "interface class IC; endclass\n\
             {typedefs}\n\
             interface class J extends Via; endclass\n\
             class D implements J; endclass\n\
             module top; D d = new; endmodule\n"
        )
    },
    element: "IC",
    class: "IC",
    keyword: "extends",
    path: "Via",
    verb: "extended",
    derived: Some("J"),
    reads_member: false,
};

pub const FORMS: [Form; 6] = [
    SIMPLE_NAME,
    IN_A_CLASS,
    IN_A_PACKAGE,
    SPECIALIZATION,
    IMPLEMENTS,
    INTERFACE_CLASS_EXTENDS,
];

/// One way a design uses a class whose `extends` clause names a type
/// parameter of its own header, `class D #(type T) extends T` (IEEE
/// 1800-2017 §8.25, §8.13): the parameter is given a type that is no class,
/// or is given the class `K`.
pub struct ParameterForm {
    pub name: &'static str,
    /// The program in which the parameter is given a type that is no class.
    no_class: fn() -> String,
    /// The same program in which the parameter is given the class `K`.
    a_class: fn() -> String,
    /// What the parameter is given, as the diagnostic names it.
    what: &'static str,
    /// The text that gives the parameter the type that is no class, and the
    /// offset of its name in it.
    #[allow(dead_code)] // the differential test alone reads where a reference reports
    given: (&'static str, usize),
    /// Whether `top` reads `d.k`, a member the class `K` declares.
    pub reads_member: bool,
}

impl ParameterForm {
    /// The program in which the parameter is given a type that is no class.
    pub fn no_class(&self) -> String {
        (self.no_class)()
    }

    /// The same program in which the parameter is given the class `K`.
    pub fn a_class(&self) -> String {
        (self.a_class)()
    }

    /// What name resolution reports of `program`, a program of this form in
    /// which the parameter is given a type that is no class: the clause, at
    /// the name of the parameter, and the member `top` reads through a
    /// class the clause gives no base.
    pub fn reported(&self, file: &str, program: &str) -> Vec<String> {
        let mut reported = vec![format!(
            "{file}:{}: error: `T` is given {}, which is not a class and cannot be extended",
            position(program, "extends T", 8),
            self.what
        )];
        reported.extend(self.member_read(file, program));
        reported
    }

    /// What name resolution reports of `program`, a program of this form in
    /// which the parameter is given a class: nothing at the clause, and the
    /// member `top` reads as it does where no base is bound through a type
    /// parameter.
    pub fn scalar_reported(&self, file: &str, program: &str) -> Vec<String> {
        self.member_read(file, program)
    }

    fn member_read(&self, file: &str, program: &str) -> Vec<String> {
        self.reads_member
            .then(|| {
                format!(
                    "{file}:{}: error: `d` is a variable and has no member `k` (d.k)",
                    position(program, "d.k", 2)
                )
            })
            .into_iter()
            .collect()
    }

    /// The line and the column of the name that gives the parameter the
    /// type that is no class: the pinned Verilator reports there, where name
    /// resolution reports the clause.
    #[allow(dead_code)] // the differential test alone reads where a reference reports
    pub fn verilator_at(&self, program: &str) -> String {
        position(program, self.given.0, self.given.1)
    }
}

/// `class K`, the `typedefs`, the class whose clause names the parameter
/// and whose default is `default`, and the `module`.
fn parameter_base(typedefs: &str, default: &str, module: &str) -> String {
    format!(
        "class K; int k; endclass\n\
         {typedefs}\
         class D #(type T = {default}) extends T; endclass\n\
         {module}"
    )
}

/// `Via` declares a dimension.
const ARRAY: &str = "typedef K Via[2];\n";
/// `Via` names the class.
const SCALAR: &str = "typedef K Via;\n";

/// The module that uses the class by its default alone.
const USES_DEFAULT: &str = "module top; D d = new; endmodule\n";

/// The module whose use assigns `Via` to the parameter.
const ASSIGNS: &str = "module top; D #(Via) d = new; int v = d.k; endmodule\n";

/// The module one use of which keeps the default and the other of which
/// assigns `Via`.
const MIXED: &str = "module top; D a = new; D #(Via) b = new; endmodule\n";

/// The array is the default of the parameter, and `top` reads `d.k`.
const DEFAULT_READS: ParameterForm = ParameterForm {
    name: "default_reads_member",
    no_class: || parameter_base(ARRAY, "Via", READS_MEMBER),
    a_class: || parameter_base(SCALAR, "Via", READS_MEMBER),
    what: "an array type",
    given: ("type T = Via", 9),
    reads_member: true,
};

/// The array is the default of the parameter, and no member is read.
const DEFAULT: ParameterForm = ParameterForm {
    name: "default",
    no_class: || parameter_base(ARRAY, "Via", USES_DEFAULT),
    a_class: || parameter_base(SCALAR, "Via", USES_DEFAULT),
    what: "an array type",
    given: ("type T = Via", 9),
    reads_member: false,
};

/// The assignment of a use gives the array.
const OVERRIDE: ParameterForm = ParameterForm {
    name: "override",
    no_class: || parameter_base(ARRAY, "K", ASSIGNS),
    a_class: || parameter_base(SCALAR, "K", ASSIGNS),
    what: "an array type",
    given: ("D #(Via)", 4),
    reads_member: true,
};

/// One use gives the class and another the array.
const TWO_USES: ParameterForm = ParameterForm {
    name: "two_uses",
    no_class: || parameter_base(ARRAY, "K", MIXED),
    a_class: || parameter_base(SCALAR, "K", MIXED),
    what: "an array type",
    given: ("D #(Via)", 4),
    reads_member: false,
};

/// The default of the parameter is a built-in type.
const GIVEN_INT: ParameterForm = ParameterForm {
    name: "given_int",
    no_class: || parameter_base("", "int", READS_MEMBER),
    a_class: || parameter_base("", "K", READS_MEMBER),
    what: "`int`",
    given: ("type T = int", 9),
    reads_member: true,
};

pub const PARAMETER_FORMS: [ParameterForm; 5] =
    [DEFAULT_READS, DEFAULT, OVERRIDE, TWO_USES, GIVEN_INT];

/// A used specialization whose base is an interface class, paired with one
/// whose base is an ordinary class (IEEE 1800-2017 §8.26.2).
pub struct InterfaceBaseCase {
    pub name: &'static str,
    pub at: &'static str,
    pub interface: String,
    pub ordinary: String,
}

pub fn interface_base_cases() -> [InterfaceBaseCase; 9] {
    fn pair(
        name: &'static str,
        at: &'static str,
        program: impl Fn(&str, &str) -> String,
    ) -> InterfaceBaseCase {
        InterfaceBaseCase {
            name,
            at,
            interface: program("interface class IC", "IC"),
            ordinary: program("class K", "K"),
        }
    }

    let derived = |base: &str| format!("class D #(type T = {base}) extends T; endclass\n");
    let overridable = format!(
        "class K; endclass\ninterface class IC; endclass\n{}",
        derived("K")
    );
    [
        pair("default", "2:32", |decl, base| {
            format!("{decl}; endclass\n{}{USES_DEFAULT}", derived(base))
        }),
        pair("override", "3:31", |_, base| {
            format!("{overridable}module top; D #({base}) d = new; endmodule\n")
        }),
        pair("two_uses", "3:31", |_, base| {
            format!("{overridable}module top; D a = new; D #({base}) b = new; endmodule\n")
        }),
        pair("typedef", "3:33", |decl, base| {
            format!(
                "{decl}; endclass\ntypedef {base} TIC;\n{}{USES_DEFAULT}",
                derived("TIC")
            )
        }),
        pair("forwarded", "3:31", |_, base| {
            format!("{overridable}class G #(type U = {base}); D #(U) d; endclass\nmodule top; G g = new; endmodule\n")
        }),
        pair("parameterized", "2:39", |decl, base| {
            format!(
                "{decl} #(type V = int); endclass\n{}{USES_DEFAULT}",
                derived(&format!("{base} #(int)"))
            )
        }),
        pair("import", "3:32", |decl, base| {
            format!(
                "package p; {decl}; endclass endpackage\nimport p::*;\n{}{USES_DEFAULT}",
                derived(base)
            )
        }),
        pair("qualified", "2:35", |decl, base| {
            format!(
                "package p; {decl}; endclass endpackage\n{}{USES_DEFAULT}",
                derived(&format!("p::{base}"))
            )
        }),
        pair("virtual", "2:40", |decl, base| {
            format!(
                "{decl}; endclass\nvirtual {}module top; D d; endmodule\n",
                derived(base)
            )
        }),
    ]
}
