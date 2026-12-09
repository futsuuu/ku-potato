//! Checks that generated code coexists with caller names and lint settings.

#![allow(non_upper_case_globals)]
#![deny(missing_docs)]

/// A constant named like a generated method.
pub const router: () = ();
/// A constant named like an implementation binding.
pub const __implementation: () = ();
/// A constant named like an argument binding.
pub const __argument_0: () = ();

/// Greets callers.
#[aide_trait::api]
pub trait Greeting {
    /// Returns a greeting for the given name.
    #[endpoint(POST, "/greet")]
    async fn greet(&self, name: axum::Json<String>) -> axum::Json<String>;
}

#[test]
fn generates_a_document_beside_unrelated_constants() {
    let api = GreetingDocument::generate_openapi().unwrap();
    assert_eq!(api.operations().count(), 1);
}
