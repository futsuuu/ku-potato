#[test]
fn checks_trait_implementations() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
