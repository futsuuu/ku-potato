#![doc = include_str!("../README.md")]

extern crate self as aide_trait;

pub use aide_trait_macros::api;

#[cfg(doctest)]
#[doc = include_str!("../tests/compile_fail.md")]
mod compile_fail {}

#[doc(hidden)]
pub mod __private;

/// An error encountered while generating the OpenAPI document.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct Error(#[from] Problem);

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error("{method} {path}: {problem}")]
    Operation {
        method: &'static str,
        path: &'static str,
        #[source]
        problem: OperationProblem,
    },
    #[error("invalid component schema name {name:?}: expected [a-zA-Z0-9._-]+")]
    InvalidSchemaName { name: String },
}

#[derive(Debug, thiserror::Error)]
enum OperationProblem {
    #[error("the return type must infer at least one response")]
    MissingResponse,
    #[error("more than one inferred response for {status}")]
    ConflictingStatus { status: aide::openapi::StatusCode },
    #[error("more than one inferred response for default")]
    ConflictingDefault,
    #[error("HEAD response {status} must not document a body")]
    HeadResponseContent { status: String },
    #[error("duplicate {location} parameter `{name}`")]
    DuplicateParameter {
        location: &'static str,
        name: String,
    },
    #[error("expected required path parameters {expected:?}, found {actual:?} (name, required)")]
    PathParameters {
        expected: &'static [&'static str],
        actual: Vec<(String, bool)>,
    },
}
