use syn::spanned::Spanned as _;
use syn::visit::Visit as _;

pub struct Route {
    pub method: syn::Ident,
    pub path: syn::LitStr,
}

impl syn::parse::Parse for Route {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let method: syn::Ident = input.parse()?;
        let name = match method.to_string().as_str() {
            "DELETE" => "delete",
            "GET" => "get",
            "HEAD" => "head",
            "OPTIONS" => "options",
            "PATCH" => "patch",
            "POST" => "post",
            "PUT" => "put",
            "TRACE" => "trace",
            _ => {
                return Err(syn::Error::new_spanned(
                    method,
                    "expected an OpenAPI HTTP method",
                ));
            }
        };
        input.parse::<syn::Token![,]>()?;
        Ok(Self {
            method: syn::Ident::new(name, method.span()),
            path: input.parse()?,
        })
    }
}

pub struct Path {
    pub shape: String,
    pub captures: Vec<String>,
}

pub fn parse_path(path: &syn::LitStr) -> syn::Result<Path> {
    let invalid_path = || {
        syn::Error::new_spanned(
            path,
            "expected an absolute path with literal or `{name}` segments",
        )
    };
    let value = path.value();
    let segments = value.strip_prefix('/').ok_or_else(invalid_path)?;
    let mut shape = String::from("/");
    let mut captures = Vec::new();
    let mut segments = segments.split('/').peekable();
    while let Some(segment) = segments.next() {
        if let Some(name) = segment
            .strip_prefix('{')
            .and_then(|part| part.strip_suffix('}'))
        {
            if !is_unreserved(name) {
                return Err(invalid_path());
            }
            if name.starts_with("__private__axum_nest_tail_param")
                || name.starts_with("__private__axum_fallback")
            {
                return Err(syn::Error::new_spanned(
                    path,
                    format!("path parameter `{name}` is reserved by Axum"),
                ));
            }
            if captures.iter().any(|capture| capture == name) {
                return Err(syn::Error::new_spanned(
                    path,
                    format!("duplicate path parameter `{name}`"),
                ));
            }
            if captures.len() == 25 {
                return Err(syn::Error::new_spanned(
                    path,
                    "Axum supports at most 25 path parameters",
                ));
            }
            captures.push(name.to_owned());
            shape.push_str("{}");
        } else if !(is_unreserved(segment) && !matches!(segment, "." | "..")
            || segment.is_empty() && segments.peek().is_none())
        {
            return Err(invalid_path());
        } else {
            shape.push_str(segment);
        }
        if segments.peek().is_some() {
            shape.push('/');
        }
    }
    Ok(Path { shape, captures })
}

#[test]
fn parses_paths_shared_by_axum_and_openapi() {
    for (literal, shape, captures) in [
        ("/", "/", &[][..]),
        ("/file.json/", "/file.json/", &[][..]),
        (
            "/{item-id}/parts/{part}",
            "/{}/parts/{}",
            &["item-id", "part"][..],
        ),
    ] {
        let path = parse_path(&syn::LitStr::new(literal, proc_macro2::Span::call_site())).unwrap();
        assert_eq!(path.shape, shape);
        assert_eq!(path.captures, captures);
    }
    for literal in [
        "not/absolute",
        "//file",
        "/..",
        "/{*rest}",
        "/{id}.json",
        "/{id}/{id}",
        "/items?x=1",
    ] {
        assert!(
            parse_path(&syn::LitStr::new(literal, proc_macro2::Span::call_site())).is_err(),
            "{literal}"
        );
    }
}

#[test]
fn rejects_paths_that_exceed_axums_capture_limit() {
    let make_path = |count| {
        let path = (0..count)
            .map(|index| format!("/{{p{index}}}"))
            .collect::<String>();
        syn::LitStr::new(&path, proc_macro2::Span::call_site())
    };
    assert!(parse_path(&make_path(25)).is_ok());
    assert!(parse_path(&make_path(26)).is_err());
}

#[test]
fn rejects_axums_reserved_capture_names() {
    for name in [
        "__private__axum_nest_tail_param",
        "__private__axum_fallback_suffix",
    ] {
        let path = syn::LitStr::new(&format!("/{{{name}}}"), proc_macro2::Span::call_site());
        let Err(error) = parse_path(&path) else {
            panic!("accepted reserved path parameter `{name}`");
        };
        assert_eq!(
            error.to_string(),
            format!("path parameter `{name}` is reserved by Axum")
        );
    }
}

fn is_unreserved(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'))
}

pub fn take_route(method: &mut syn::TraitItemFn) -> syn::Result<Route> {
    let mut route = None;
    for attr in &method.attrs {
        if attr.path().is_ident("endpoint") {
            if route.is_some() {
                return Err(syn::Error::new_spanned(
                    attr,
                    "duplicate `#[endpoint(...)]`",
                ));
            }
            route = Some(attr.parse_args()?);
        } else if !attr.path().is_ident("doc") {
            return Err(syn::Error::new_spanned(
                attr,
                "only documentation and `#[endpoint(...)]` are supported on endpoints",
            ));
        }
    }
    method.attrs.retain(|attr| attr.path().is_ident("doc"));
    route.ok_or_else(|| {
        syn::Error::new_spanned(
            &method.sig.ident,
            "missing `#[endpoint(METHOD, \"/path\")]`",
        )
    })
}

pub fn check_signature(method: &syn::TraitItemFn) -> syn::Result<()> {
    let sig = &method.sig;
    if let Some(body) = &method.default {
        return Err(syn::Error::new_spanned(
            body,
            "endpoint declarations cannot have a default body",
        ));
    }
    if sig.asyncness.is_none()
        || sig.constness.is_some()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
    {
        return Err(syn::Error::new(
            sig.fn_token.span,
            "expected a safe `async fn` endpoint declaration",
        ));
    }
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &sig.generics,
            "generic endpoints and `where` clauses are not supported",
        ));
    }
    match sig.receiver() {
        Some(receiver)
            if receiver.attrs.is_empty()
                && matches!(receiver.reference, Some((_, None)))
                && receiver.mutability.is_none()
                && receiver.colon_token.is_none() => {}
        _ => {
            return Err(syn::Error::new(
                sig.inputs.span(),
                "endpoint receiver must be `&self`",
            ));
        }
    }
    for arg in sig.inputs.iter().skip(1) {
        let syn::FnArg::Typed(arg) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected an extractor"));
        };
        if let Some(attr) = arg.attrs.first() {
            return Err(syn::Error::new_spanned(
                attr,
                "endpoint parameter attributes are not supported",
            ));
        }
        check_type(&arg.ty)?;
    }
    if let syn::ReturnType::Type(_, output) = &sig.output {
        check_type(output)?;
    }
    Ok(())
}

#[derive(Default)]
struct CheckType {
    error: Option<syn::Error>,
}

impl<'ast> syn::visit::Visit<'ast> for CheckType {
    fn visit_type(&mut self, ty: &'ast syn::Type) {
        if self.error.is_some() {
            return;
        }
        if matches!(
            ty,
            syn::Type::ImplTrait(_) | syn::Type::Infer(_) | syn::Type::Macro(_)
        ) {
            self.error = Some(syn::Error::new_spanned(
                ty,
                "endpoint types must be concrete; `impl Trait`, `_`, and type macros are not supported",
            ));
        } else {
            syn::visit::visit_type(self, ty);
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if self.error.is_some() {
            return;
        }
        if path
            .segments
            .first()
            .is_some_and(|segment| segment.ident == "Self")
        {
            self.error = Some(syn::Error::new_spanned(
                path,
                "endpoint types cannot depend on `Self`",
            ));
        } else {
            syn::visit::visit_path(self, path);
        }
    }
}

fn check_type(ty: &syn::Type) -> syn::Result<()> {
    let mut check = CheckType::default();
    check.visit_type(ty);
    check.error.map_or(Ok(()), Err)
}
