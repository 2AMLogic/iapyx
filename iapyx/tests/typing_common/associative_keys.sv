function automatic int wildcard_key(input bit reverse_order);
  int a[*];
  if (reverse_order) begin a[-1] = 2; a[8'hff] = 1; end
  else begin a[8'hff] = 1; a[-1] = 2; end
  if (a[8'shff] != 1) return -1;
  a[8'shff] = 3;
  if (a.num() != 2 || a[8'hff] != 3 || a[-1] != 2) return -2;
  a.delete(8'shff);
  return a.num() == 1 && !a.exists(8'shff) && !a.exists(8'hff)
         && a.exists(-1) && a[-1] == 2;
endfunction

function automatic int inline_key();
  int a[int][$]; int found;
  found = a.exists(a[0].pop_back());
  return 10*found + a.num();
endfunction

function automatic int temporary_key();
  int a[int][$]; int key; int found;
  key = a[0].pop_back(); found = a.exists(key);
  return 10*found + a.num();
endfunction
