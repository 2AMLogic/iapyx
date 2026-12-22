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

/// An override can specialize the nested class it gives to the child
/// (IEEE 1800 §6.20.3, §8.25.1). Each candidate field type has a distinct member.
pub fn class_override(inner_params: &str, children: &str, instances: &str, read: &str) -> String {
    format!(
        "typedef struct packed {{int a;}} s_t;\n\
         typedef struct packed {{int c;}} t_t;\n\
         typedef struct packed {{int d;}} d_t;\n\
         class Outer; class Inner #({inner_params}); X f; endclass endclass\n\
         module child #(type U = int); U h; endmodule\n\
         module m #(type T = Outer, type A = t_t); {children} endmodule\n\
         module top; {instances} int y; initial y = {read}; endmodule\n"
    )
}
