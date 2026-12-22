//! A typedef of an array of a class named by an `extends` or an
//! `implements` clause. Each clause takes a class type (IEEE 1800-2017
//! §8.13, §8.26.2, A.1.2), and an array of class handles is not one
//! (§7.4). Each form is one way such a clause is written, and reads its
//! program with the typedef `Via` declared as an array or as the scalar
//! typedef that does name the class.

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
