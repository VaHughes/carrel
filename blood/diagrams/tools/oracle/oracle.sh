#!/bin/bash
# oracle.sh art FILE: the Rust oracle in four processes
O=$WORK; t=$(mktemp -d $O/tmpXXXX)
split -n l/4 "$2" $t/p.
for f in $t/p.??; do $O/target/release/mermaid-oracle "$1" $f > $f.out & done; wait
cat $t/p.??.out; rm -rf $t
