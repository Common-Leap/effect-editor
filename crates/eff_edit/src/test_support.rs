//! Helpers for the tests of this crate and of the programs built on it. They panic on what
//! they cannot find, as a test should.

/// The program the part `name` of set `set_name` draws with, as its own file's container
/// holds it, and the models it names that the file has.
pub fn part_program(
    file: &effect_library::NamcoEffectFile,
    set_name: &str,
    name: &str,
) -> (String, Vec<u64>) {
    let ptcl = file.ptcl_file.as_ref().unwrap();
    let set = ptcl
        .emitter_list
        .emitter_sets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(set_name))
        .unwrap_or_else(|| panic!("{set_name}"));
    let mut found = None;
    crate::export::visit_emitters_ref(&set.emitters, &mut |em| {
        if em.data.display_name() == name && found.is_none() {
            found = Some(em.data.clone());
        }
    });
    let data = found.unwrap_or_else(|| panic!("{name} in {set_name}"));
    let bnsh = effect_library::bnsh::BnshFile::read(
        ptcl.shader_info
            .as_ref()
            .unwrap()
            .binary_data
            .as_ref()
            .unwrap(),
    )
    .expect("bnsh parses");
    let index = data.shader_references.shader_index as usize;
    let models = ptcl
        .primitive_info
        .as_ref()
        .map(|p| p.descriptors.iter().map(|d| d.id).collect::<Vec<_>>())
        .unwrap_or_default();
    (
        format!("{:?}", bnsh.variations[index].binary_program),
        [
            data.particle_data.primitive_id,
            data.shape_info.primitive_index,
        ]
        .into_iter()
        .filter(|id| models.contains(id))
        .collect(),
    )
}
