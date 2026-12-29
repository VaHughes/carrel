//! Writes src/quoted_table.blood: the characters that Rust's `{:?}` of a string
//! writes as `\u{..}`.
//!
//!     rustc +1.97 -o /tmp/gen blood/carrel/tools/gen_quoted.rs && /tmp/gen > blood/carrel/src/quoted_table.blood
fn main() {
    let (mut from, mut to): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
    for c in 0..=0x10_FFFFu32 {
        let escaped = char::from_u32(c).is_none_or(|c| format!("{:?}", c.to_string()).starts_with("\"\\u"));
        match to.last_mut() {
            Some(last) if escaped && *last + 1 == c => *last = c,
            _ if escaped => {
                from.push(c);
                to.push(c);
            }
            _ => {}
        }
    }
    println!("/// Written by tools/gen_quoted.rs, from Rust 1.97.");
    println!("namespace carrel.command\n");
    for (name, of, list) in [("FROM", "first", &from), ("TO", "last", &to)] {
        println!("/// The {of} of each run of characters that are written as an escape.");
        println!("const {name}: [u32; {}] = [", list.len());
        for row in list.chunks(12) {
            println!("    {},", row.iter().map(|c| format!("{c:#x}")).collect::<Vec<_>>().join(", "));
        }
        println!("]");
        if name == "FROM" {
            println!();
        }
    }
}
