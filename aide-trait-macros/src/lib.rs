mod endpoint;

use quote::{format_ident, quote};
use syn::ext::IdentExt as _;
use syn::spanned::Spanned as _;

#[proc_macro_attribute]
pub fn api(
    args: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    syn::parse_macro_input!(args as syn::parse::Nothing);
    let mut declaration = syn::parse_macro_input!(item as syn::ItemTrait);
    resolve_crate()
        .and_then(|runtime| expand_api(&mut declaration, &runtime))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn resolve_crate() -> syn::Result<proc_macro2::TokenStream> {
    let name = match proc_macro_crate::crate_name("aide-trait") {
        Ok(proc_macro_crate::FoundCrate::Itself) => "aide_trait".into(),
        Ok(proc_macro_crate::FoundCrate::Name(name)) => name,
        Err(error) => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                format!("add `aide-trait` as a dependency: {error}"),
            ));
        }
    };
    let name = syn::Ident::new_raw(&name, proc_macro2::Span::call_site());
    Ok(quote!(::#name))
}

fn quote_documentation(attrs: &[syn::Attribute]) -> proc_macro2::TokenStream {
    let mut docs = attrs.iter().filter_map(|attr| match &attr.meta {
        syn::Meta::NameValue(meta) if meta.path.is_ident("doc") => Some(&meta.value),
        _ => None,
    });
    match docs.next() {
        Some(first) => quote!(::core::concat!(#first #(, "\n", #docs)*)),
        None => quote!(""),
    }
}

struct RegisteredPath {
    value: String,
    methods: std::collections::HashSet<String>,
}

fn expand_api(
    declaration: &mut syn::ItemTrait,
    runtime: &proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    if !declaration.generics.params.is_empty()
        || declaration.generics.where_clause.is_some()
        || !declaration.supertraits.is_empty()
        || declaration.unsafety.is_some()
        || declaration.auto_token.is_some()
        || declaration.restriction.is_some()
    {
        return Err(syn::Error::new_spanned(
            &declaration.ident,
            "expected a safe, non-generic trait with no supertraits or `where` clause",
        ));
    }
    if let Some(attr) = declaration
        .attrs
        .iter()
        .find(|attr| !attr.path().is_ident("doc"))
    {
        return Err(syn::Error::new_spanned(
            attr,
            "only documentation is supported on an API trait",
        ));
    }
    if declaration.items.is_empty() {
        return Err(syn::Error::new_spanned(
            &declaration.ident,
            "an API trait must declare at least one endpoint",
        ));
    }

    let documentation = quote_documentation(&declaration.attrs);
    let name = &declaration.ident;
    let title = name.unraw().to_string();
    let document_type = format_ident!("{title}Document");
    let document_doc = format!("OpenAPI document generator for `{name}`.");
    let vis = &declaration.vis;
    let implementation = format_ident!(
        "__aide_trait_implementation",
        span = proc_macro2::Span::mixed_site()
    );
    let support = quote!(#runtime::__private);
    let mut paths = std::collections::HashMap::new();
    let mut operations = Vec::new();
    let mut handlers = Vec::new();
    for item in &mut declaration.items {
        let syn::TraitItem::Fn(endpoint) = item else {
            return Err(syn::Error::new_spanned(
                item,
                "API traits may only contain endpoint methods",
            ));
        };
        if endpoint.sig.ident.unraw() == "router" {
            return Err(syn::Error::new_spanned(
                &endpoint.sig.ident,
                "`router` is reserved for the generated router method",
            ));
        }
        let endpoint::Route { method, path } = endpoint::take_route(endpoint)?;
        endpoint::check_signature(endpoint)?;
        let endpoint::Path { shape, captures } = endpoint::parse_path(&path)?;
        let path_value = path.value();
        let registered = paths.entry(shape).or_insert_with(|| RegisteredPath {
            value: path_value.clone(),
            methods: std::collections::HashSet::new(),
        });
        if registered.value != path_value {
            return Err(syn::Error::new_spanned(
                path,
                format!(
                    "path conflicts with `{}`: use the same names for matching path parameters",
                    registered.value
                ),
            ));
        }
        let verb = method.to_string();
        if !registered.methods.insert(verb.clone()) {
            return Err(syn::Error::new_spanned(
                path,
                format!(
                    "duplicate {} endpoint for this path",
                    verb.to_ascii_uppercase()
                ),
            ));
        }

        let function = &endpoint.sig.ident;
        let operation_id = function.unraw().to_string();
        let operation_documentation = quote_documentation(&endpoint.attrs);
        let output = match &endpoint.sig.output {
            syn::ReturnType::Default => quote!(()),
            syn::ReturnType::Type(_, ty) => quote!(#ty),
        };
        let inputs: Vec<_> = endpoint
            .sig
            .inputs
            .iter()
            .filter_map(|arg| match arg {
                syn::FnArg::Receiver(_) => None,
                syn::FnArg::Typed(arg) => Some(&arg.ty),
            })
            .collect();
        let arguments = (0..inputs.len())
            .map(|index| {
                format_ident!(
                    "__aide_trait_argument_{index}",
                    span = proc_macro2::Span::mixed_site()
                )
            })
            .collect::<Vec<_>>();

        operations.push(quote! {
            .api_route_docs(#path, #support::Endpoint {
                method: #verb,
                path: #path,
                captures: &[#(#captures),*],
                operation_id: #operation_id,
                documentation: #operation_documentation,
            }.describe_operation::<(#(#inputs,)*), #output>()?)
        });
        handlers.push(quote! {
            .route(#path, {
                let #implementation = ::std::sync::Arc::clone(&#implementation);
                #support::axum::routing::#method(move |#(#arguments: #inputs),*| async move {
                    <Self as #name>::#function(&*#implementation, #(#arguments),*).await
                })
            })
        });
        endpoint.sig.asyncness = None;
        endpoint.sig.output = syn::parse_quote_spanned!(endpoint.sig.output.span()=>
            -> impl ::core::future::Future<Output = #output> + ::core::marker::Send
        );
    }

    declaration.items.push(syn::parse_quote! {
        /// Build an Axum router that dispatches to this implementation.
        fn router(self) -> #support::axum::Router
        where
            Self: ::core::marker::Sized + ::core::marker::Send + ::core::marker::Sync + 'static,
        {
            let #implementation = ::std::sync::Arc::new(self);
            #support::axum::Router::new() #(#handlers)*
        }
    });

    Ok(quote! {
        #declaration

        #[doc = #document_doc]
        #vis struct #document_type;

        impl #document_type {
            /// Generate the OpenAPI document.
            #vis fn generate_openapi() -> ::core::result::Result<#support::aide::openapi::OpenApi, #runtime::Error> {
                #support::generate_openapi(
                    #title,
                    ::core::env!("CARGO_PKG_VERSION"),
                    #documentation,
                    || ::core::result::Result::Ok(#support::aide::axum::ApiRouter::new() #(#operations)*),
                )
            }
        }
    })
}

#[test]
fn rejects_endpoint_named_router() {
    let mut declaration = syn::parse_quote! {
        trait Resources {
            #[endpoint(GET, "/")]
            async fn r#router(&self);
        }
    };
    let error = expand_api(&mut declaration, &quote!(::aide_trait)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "`router` is reserved for the generated router method"
    );
}

#[test]
fn rejects_duplicate_or_aliased_paths() {
    for (method, path, expected) in [
        ("GET", "/{item}", "duplicate GET"),
        ("PUT", "/{other}", "path conflicts"),
    ] {
        let method = syn::Ident::new(method, proc_macro2::Span::call_site());
        let mut declaration = syn::parse_quote! {
            trait Resources {
                #[endpoint(GET, "/{item}")]
                async fn get(&self);
                #[endpoint(#method, #path)]
                async fn update(&self);
            }
        };
        let error = expand_api(&mut declaration, &quote!(::aide_trait)).unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}
