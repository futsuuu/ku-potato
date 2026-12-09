pub use aide;
pub use axum;

pub struct Endpoint {
    pub method: &'static str,
    pub path: &'static str,
    pub captures: &'static [&'static str],
    pub operation_id: &'static str,
    pub documentation: &'static str,
}

impl Endpoint {
    pub fn describe_operation<I, O>(
        &self,
    ) -> Result<aide::axum::routing::ApiMethodDocs, crate::Error>
    where
        I: aide::operation::OperationInput,
        O: aide::operation::OperationOutput,
    {
        self.infer_operation::<I, O>()
            .map(|operation| aide::axum::routing::ApiMethodDocs::new(self.method, operation))
            .map_err(|problem| {
                crate::Problem::Operation {
                    method: self.method,
                    path: self.path,
                    problem,
                }
                .into()
            })
    }

    fn infer_operation<I, O>(&self) -> Result<aide::openapi::Operation, crate::OperationProblem>
    where
        I: aide::operation::OperationInput,
        O: aide::operation::OperationOutput,
    {
        aide::generate::in_context(|context| {
            let mut operation = aide::openapi::Operation::default();
            I::operation_input(context, &mut operation);

            let inferred = O::inferred_responses(context, &mut operation);
            if inferred.is_empty() {
                return Err(crate::OperationProblem::MissingResponse);
            }
            add_inferred_responses(&mut operation, inferred)?;
            let early = I::inferred_early_responses(context, &mut operation);
            add_inferred_responses(&mut operation, early)?;

            if self.method == "head"
                && let Some(responses) = &operation.responses
            {
                check_head_responses(responses)?;
            }
            self.check_parameters(&operation)?;
            operation.operation_id = Some(self.operation_id.into());
            let Documentation {
                summary,
                description,
            } = split_documentation(self.documentation);
            if summary.is_some() {
                operation.summary = summary;
            }
            if description.is_some() {
                operation.description = description;
            }
            Ok(operation)
        })
    }

    fn check_parameters(
        &self,
        operation: &aide::openapi::Operation,
    ) -> Result<(), crate::OperationProblem> {
        let mut seen = std::collections::HashSet::new();
        let mut actual = Vec::new();
        for parameter in operation
            .parameters
            .iter()
            .filter_map(|parameter| parameter.as_item())
        {
            let data = parameter.parameter_data_ref();
            let name = data.name.as_str();
            let location = match parameter {
                aide::openapi::Parameter::Query { .. } => "query",
                aide::openapi::Parameter::Header { .. } => "header",
                aide::openapi::Parameter::Cookie { .. } => "cookie",
                aide::openapi::Parameter::Path { .. } => {
                    actual.push((name, data.required));
                    "path"
                }
            };
            if !seen.insert((location, name)) {
                return Err(crate::OperationProblem::DuplicateParameter {
                    location,
                    name: name.into(),
                });
            }
        }
        if self.captures.len() == actual.len()
            && self
                .captures
                .iter()
                .all(|name| actual.contains(&(*name, true)))
        {
            return Ok(());
        }
        Err(crate::OperationProblem::PathParameters {
            expected: self.captures,
            actual: actual
                .into_iter()
                .map(|(name, required)| (name.into(), required))
                .collect(),
        })
    }
}

fn add_inferred_responses(
    operation: &mut aide::openapi::Operation,
    inferred: Vec<(Option<u16>, aide::openapi::Response)>,
) -> Result<(), crate::OperationProblem> {
    let responses = operation.responses.get_or_insert_with(Default::default);
    for (status, response) in inferred {
        let response = aide::openapi::ReferenceOr::Item(response);
        match status {
            Some(status) => {
                if responses
                    .responses
                    .insert(aide::openapi::StatusCode::Code(status), response)
                    .is_some()
                {
                    return Err(crate::OperationProblem::ConflictingStatus { status });
                }
            }
            None => {
                if responses.default.replace(response).is_some() {
                    return Err(crate::OperationProblem::ConflictingDefault);
                }
            }
        }
    }
    Ok(())
}

fn check_head_responses(
    responses: &aide::openapi::Responses,
) -> Result<(), crate::OperationProblem> {
    let with_status = responses
        .responses
        .iter()
        .map(|(status, response)| (Some(status), response));
    let default = responses.default.iter().map(|response| (None, response));
    for (status, response) in with_status.chain(default) {
        if response
            .as_item()
            .is_some_and(|response| !response.content.is_empty())
        {
            return Err(crate::OperationProblem::HeadResponseContent {
                status: status.map_or_else(|| "default".into(), ToString::to_string),
            });
        }
    }
    Ok(())
}

struct Documentation {
    summary: Option<String>,
    description: Option<String>,
}

fn split_documentation(docs: &str) -> Documentation {
    let indentation = docs
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_ascii_start().len())
        .min()
        .unwrap_or_default();
    let mut lines = docs
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                ""
            } else {
                &line[indentation..]
            }
        })
        .skip_while(|line| line.is_empty());
    let summary = lines
        .by_ref()
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut description = lines
        .skip_while(|line| line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    description.truncate(description.trim_end_matches('\n').len());

    Documentation {
        summary: (!summary.is_empty()).then_some(summary),
        description: (!description.is_empty()).then_some(description),
    }
}

pub fn generate_openapi(
    title: &str,
    version: &str,
    documentation: &str,
    describe_routes: impl FnOnce() -> Result<aide::axum::ApiRouter, crate::Error> + Send,
) -> Result<aide::openapi::OpenApi, crate::Error> {
    // Aide stores settings and pending schemas in a thread-local context that
    // it does not let us save and restore. A fresh thread starts with defaults.
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                aide::generate::in_context(|context| {
                    context.schema = schemars::generate::SchemaSettings::draft2020_12()
                        .with(|settings| settings.definitions_path = "#/components/schemas/".into())
                        .into_generator();
                });
                let router = describe_routes()?;
                let Documentation {
                    summary,
                    description,
                } = split_documentation(documentation);
                let mut api = aide::openapi::OpenApi {
                    openapi: "3.1.0".into(),
                    info: aide::openapi::Info {
                        title: title.into(),
                        version: version.into(),
                        summary,
                        description,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let _ = router.finish_api(&mut api);
                for name in api
                    .components
                    .iter()
                    .flat_map(|components| components.schemas.keys())
                {
                    if name.is_empty()
                        || !name.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
                        })
                    {
                        return Err(crate::Problem::InvalidSchemaName { name: name.clone() }.into());
                    }
                }
                Ok(api)
            })
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}
