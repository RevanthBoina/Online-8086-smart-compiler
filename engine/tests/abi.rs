#[test]
fn abi_version_is_stable() {
    assert_eq!(assembly_engine::engine_abi_version(), 1);
}
