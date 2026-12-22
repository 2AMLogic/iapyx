//! A typedef of an array of a class written before `::`. The class scope
//! resolution operator takes a class type (IEEE 1800-2017 §8.23), and an
//! array of class handles is not one. Each form is one place such a path is
//! written, and reads its program with the typedef `Via` declared as an
//! array or as the scalar typedef that does name the class.

const B: &str = "class B; int b; endclass\n";
const BOX: &str = "class Box #(type X = int); typedef X TD; endclass\n";

/// One place a path through the typedef `Via` is written.
pub struct Form {
    pub name: &'static str,
    /// The program, given the declarations that declare `Via`.
    program: fn(&str) -> String,
    /// The class `Via` is a typedef of, or of an array of.
    element: &'static str,
    /// The path that is read through `Via`.
    pub path: &'static str,
    /// The name that reads the member `b` of `B` through the type the path
    /// names, in a program that declares a value of that type.
    pub read: Option<&'static str>,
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
}

/// The dimension of a fixed-size array, of a queue, of a dynamic array and
/// of an associative array (§7.4, §7.5, §7.8, §7.10).
pub const DIMENSIONS: [&str; 4] = ["[2]", "[$]", "[]", "[int]"];

/// The path is the type a module gives the type parameter of a child.
pub const TYPE_OVERRIDE: Form = Form {
    name: "type_override",
    program: |typedefs| {
        format!(
            "{B}{BOX}class C; {typedefs} endclass\n\
             module child #(type U = byte); U v; endmodule\n\
             module m #(type T = C); child #(.U(C::Via::TD)) u(); endmodule\n\
             module top; m a(); int value = a.u.v.b; endmodule\n"
        )
    },
    element: "Box#(B)",
    path: "C::Via::TD",
    read: Some("a.u.v.b"),
};

/// The path is the type of a declaration.
const DECLARATION_TYPE: Form = Form {
    name: "declaration_type",
    program: |typedefs| {
        format!(
            "{B}{BOX}class C; {typedefs} endclass\n\
             module top; C::Via::TD v; int value = v.b; endmodule\n"
        )
    },
    element: "Box#(B)",
    path: "C::Via::TD",
    read: Some("v.b"),
};

/// The typedef is the first name of the path.
const FIRST_NAME: Form = Form {
    name: "first_name",
    program: |typedefs| {
        format!("{B}{BOX}module top; {typedefs} Via::TD v; int value = v.b; endmodule\n")
    },
    element: "Box#(B)",
    path: "Via::TD",
    read: Some("v.b"),
};

/// The typedef is read after the name of a package.
const AFTER_A_PACKAGE: Form = Form {
    name: "after_a_package",
    program: |typedefs| {
        format!(
            "{B}{BOX}package p; {typedefs} endpackage\n\
             module top; p::Via::TD v; int value = v.b; endmodule\n"
        )
    },
    element: "Box#(B)",
    path: "p::Via::TD",
    read: Some("v.b"),
};

/// The path reads a static member of the class.
const STATIC_MEMBER: Form = Form {
    name: "static_member",
    program: |typedefs| {
        format!(
            "class K; static int s; endclass\n\
             class C; {typedefs} endclass\n\
             module top; int value = C::Via::s; endmodule\n"
        )
    },
    element: "K",
    path: "C::Via::s",
    read: None,
};

/// The class the typedef names has no parameters.
const CLASS_WITHOUT_PARAMETERS: Form = Form {
    name: "class_without_parameters",
    program: |typedefs| {
        format!(
            "{B}class K; typedef B TD; endclass\n\
             class C; {typedefs} endclass\n\
             module child #(type U = byte); U v; endmodule\n\
             module m #(type T = C); child #(.U(C::Via::TD)) u(); endmodule\n\
             module top; m a(); int value = a.u.v.b; endmodule\n"
        )
    },
    element: "K",
    path: "C::Via::TD",
    read: Some("a.u.v.b"),
};

pub const FORMS: [Form; 6] = [
    TYPE_OVERRIDE,
    DECLARATION_TYPE,
    FIRST_NAME,
    AFTER_A_PACKAGE,
    STATIC_MEMBER,
    CLASS_WITHOUT_PARAMETERS,
];
