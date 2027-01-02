- An undeclared count of a string replication in a port connection now
  declares its implicit net also where a hierarchical name holds the string,
  as in `leaf v(.p({m{child.s}}));` (IEEE 1800-2017 §6.10, §6.16). The net
  stands where the count is written, so a later `$bits(m)` in a parameter or
  a generate condition reads it. Under `` `default_nettype none `` the count
  is reported as the name the directive refuses. A packed replication still
  takes a constant count, which declares no net.
