- Name resolution declares an implicit net for an undeclared name in the port
  connections of a `bind` directive, in the target of the directive and in
  the instances it binds into (IEEE 1800 §23.11, §6.10). It reported the name
  as not declared. Under `default_nettype none` the report now says that the
  directive forbids the net.
