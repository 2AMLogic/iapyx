/// A child passes a member of its overridden type parameter on to a leaf
/// (IEEE 1800 §6.20.3). Only one of the two classes declares `P` as a type.
pub fn program(default: &str, given: &str) -> String {
    format!(
        "class Value; static int P; endclass\n\
         class Ty; typedef int P; endclass\n\
         class C; typedef {given} TD; endclass\n\
         module leaf #(type V = int); V w; endmodule\n\
         module child #(type U = {default}); leaf #(.V(U::P)) g(); endmodule\n\
         module m #(type T = C); child #(.U(T::TD)) u(); endmodule\n\
         module top; m a(); endmodule\n"
    )
}

/// A module passes a type from a class specialization on to its child.
/// The child's default differs from both the class arguments and Box's default.
fn through_class(classes: &str, actual: &str, child_probe: &str, top: &str) -> String {
    format!(
        "class B; int b; endclass\n\
         class B2; int b2; endclass\n\
         class Box #(type X = int); typedef X TD; endclass\n\
         {classes}\n\
         module child #(type U = byte); U v; {child_probe} endmodule\n\
         module m #(type T = C); child #(.U({actual})) u(); endmodule\n\
         module top; {top} endmodule\n"
    )
}

pub fn specialized_typedef(actual: &str, top: &str) -> String {
    through_class(
        "class C; typedef Box#(B) Via; endclass\nclass D; typedef Box#(B2) Via; endclass",
        actual,
        "",
        top,
    )
}

pub const TWO_TYPEDEF_INSTANCES: &str = "m a(); m #(D) d(); int value = a.u.v.b + d.u.v.b2;";

pub fn specialized_parameter() -> String {
    through_class(
        "class C #(type Y = Box#(B)); endclass",
        "T::Y::TD",
        "",
        "m #(C#()) a(); m #(C#(Box#(B2))) d(); int value = a.u.v.b + d.u.v.b2;",
    )
}

pub fn default_specialization(child_probe: &str) -> String {
    through_class(
        "class C; typedef Box Via; endclass",
        "T::Via::TD",
        child_probe,
        "m a();",
    )
}

/// The top of a design whose child reads a member of `B` through the override.
const READS_B: &str = "int value = a.u.v.b;";

/// `Via` is declared by `typedefs` as an array of a specialization, whose
/// element's scope cannot qualify `T::Via::TD`.
pub fn array_typedef(typedefs: &str) -> String {
    through_class(
        &format!("class C; {typedefs} endclass"),
        "T::Via::TD",
        "",
        &format!("m a(); {READS_B}"),
    )
}

/// The class type parameter `Y` is given an array of a specialization.
pub fn array_parameter() -> String {
    through_class(
        "typedef Box#(B) Arr[2]; class C #(type Y = Box#(B)); endclass",
        "T::Y::TD",
        "",
        &format!("m #(C#(Arr)) a(); {READS_B}"),
    )
}

pub fn bare_class() -> String {
    through_class(
        "class C; class Inner #(type X = int); typedef X TD; endclass endclass",
        "T::Inner::TD",
        "",
        "m a();",
    )
}
