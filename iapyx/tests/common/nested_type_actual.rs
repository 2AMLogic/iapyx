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
