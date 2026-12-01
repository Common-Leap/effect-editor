//! Prints the raw fields of an emitter of the vfx version given (default 22): those no named
//! attribute covers.
fn main() {
    let version = std::env::args()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(22u16);
    for f in eff_attrs::raw::fields(version) {
        println!("{}\t{:?}", f.id, f.kind);
    }
}
