- Name resolution reports a type selected with `::` through a forward type
  before its definition, `typedef class C; C::T x;`, except in a typedef
  declaration (IEEE 1800 §6.18).
