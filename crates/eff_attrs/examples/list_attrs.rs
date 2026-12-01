//! Prints every attribute of the table: id, kind, group and label, one per line.
fn main() {
    for attr in eff_attrs::table() {
        println!(
            "{}\t{:?}\t{}\t{}",
            attr.id, attr.kind, attr.group, attr.label
        );
    }
}
