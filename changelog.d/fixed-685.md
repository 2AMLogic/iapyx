- A `` `resetall `` after the last design element of a file is no longer
  reported as `` `resetall` is not allowed inside a design element `` when a
  comment or a string literal earlier in the file names `module`,
  `interface`, `package` or another keyword that opens a design element.
  The preprocessor counts such a keyword only as a token of the source: in a
  comment, a string literal, a macro string or the line of a directive it
  passes through, the keyword opens no design element, and `endmodule` and
  the like close none, so a `` `resetall `` inside a module is still
  reported after a comment that names `endmodule`. Twelve designs of the
  corpus, whose files end with `` `resetall `` and describe their ports in
  comments, were refused at preprocessing for this.
