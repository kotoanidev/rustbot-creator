//! Custom code (D-176) and the nodes of plugins (D-189).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::NodeId;
use rustbot_core::registry::{CodeInput, DataType, PropKind};
use rustbot_core::template::is_literal;
use serde_json::Value;

use crate::Error;

use super::{Body, bound, text};

impl Body<'_> {
    /// "Custom code" (D-176): the user's function in `src/`, called with the inputs. Its
    /// result is `code_<function>` for the nodes after it; an error goes to "error", or
    /// ends the handler without one, as an action's does (D-082).
    pub(super) fn custom_code(&mut self, id: &NodeId) -> Result<(TokenStream, bool), Error> {
        let graph = &self.file.graph;
        let name = text(graph, id, "function").to_owned();
        let function = format_ident!("{name}");
        let gives = text(graph, id, "result") != "none";
        let inputs = CodeInput::list(graph.nodes[id].props.get("inputs"));
        let args: Vec<TokenStream> = inputs.iter().map(|input| self.code_arg(input)).collect();
        let call = quote!(crate::user::#function(&ctx #(, #args)*).await);
        let result = format_ident!("code_{name}");
        let error = self.after(id, "error")?;
        if error.is_empty() {
            // The nodes after it are not made yet, so an unread result is allowed.
            let code = if gives {
                quote!(#[allow(unused_variables)] let #result = #call?;)
            } else {
                quote!(#call?;)
            };
            return Ok((code, true));
        }
        let then = self.after(id, "then")?;
        let (allow, value) = if gives {
            bound(&then, &result)
        } else {
            (None, quote!(_))
        };
        let log = self.log();
        // The inputs are made inside, so one that fails (e.g. no server in a DM) goes to
        // "error" too, not out of the handler.
        Ok((
            quote! {
                match (async { #call }).await {
                    #allow
                    Ok(#value) => { #then }
                    Err(error) => { #log #error }
                }
            },
            false,
        ))
    }

    /// A "Custom code" input as the Rust value its function takes (D-176).
    fn code_arg(&mut self, input: &CodeInput) -> TokenStream {
        match input.ty {
            DataType::Text => {
                let text = self.template(&input.value, false);
                // Only a template without variables is a `&str`; the others are a `String`.
                if is_literal(&input.value) {
                    quote!(String::from(#text))
                } else {
                    text
                }
            }
            DataType::Number => self.number(&input.value),
            DataType::User => self.user_id(input.variable()),
            DataType::Channel => self.channel(input.variable()),
            DataType::Role => self.role_id(input.variable()),
            DataType::Server => self.guild_id(),
            DataType::Bool => unreachable!("validation refuses a yes-or-no input"),
        }
    }

    /// A node a plugin adds (D-189): its props as `prop_<name>` locals, then the
    /// plugin's future. What it gives is `plugin_<id>_<name>` for the nodes after it; an
    /// error goes to "error", or ends the run when nothing is wired there.
    pub(super) fn plugin_node(&mut self, id: &NodeId) -> Result<(TokenStream, bool), Error> {
        let node = &self.file.graph.nodes[id];
        let kind = node.kind.clone();
        let failure = |message: String| Error::Plugin {
            graph: self.file.name.clone(),
            node: id.clone(),
            kind: kind.clone(),
            message,
        };
        let no_codegen = Error::NoCodegen {
            graph: self.file.name.clone(),
            node: id.clone(),
            kind: kind.clone(),
        };
        let Some(node_type) = self
            .registry
            .get(&kind)
            .filter(|_| !kind.starts_with("core."))
        else {
            return Err(no_codegen);
        };
        let mut lets = TokenStream::new();
        let mut props = Vec::new();
        for prop in &node_type.props {
            let value = node.props.get(&prop.name);
            let text = value.and_then(Value::as_str).unwrap_or_default();
            let expr = match prop.kind {
                PropKind::Text { templates: true } => self.template(text, false),
                PropKind::Text { templates: false } | PropKind::Choice(_) => quote!(#text),
                // An optional number left empty is 0.
                PropKind::Number { .. } if text.trim().is_empty() => quote!(0.0_f64),
                PropKind::Number { .. } => self.number(text),
                PropKind::Bool => {
                    let on = value.and_then(Value::as_bool).unwrap_or(false);
                    quote!(#on)
                }
                // The plugin host lets plugins have no other props.
                _ => return Err(no_codegen),
            };
            let local = format_ident!("prop_{}", prop.name);
            lets.extend(quote!(#[allow(unused_variables)] let #local = #expr;));
            props.push((prop.name.clone(), local.to_string()));
        }
        let code = match self.plugins.code(&kind, &props) {
            None => return Err(no_codegen),
            Some(code) => code.map_err(&failure)?,
        };
        let future: TokenStream = code
            .parse()
            .map_err(|e| failure(format!("its code is not Rust: {e}")))?;
        let call = quote!((#future).await);
        let result = node_type
            .provides
            .first()
            .map(|variable| plugin_result(&variable.name));
        let error = self.after(id, "error")?;
        if error.is_empty() {
            // The nodes after it are not made yet, so an unread result is allowed.
            let code = if let Some(result) = &result {
                quote!(#lets #[allow(unused_variables)] let #result = #call?;)
            } else {
                quote!(#lets #call?;)
            };
            return Ok((code, true));
        }
        let then = self.after(id, "then")?;
        let (allow, value) = match &result {
            Some(result) => bound(&then, result),
            None => (None, quote!(_)),
        };
        let log = self.log();
        Ok((
            quote! {
                #lets
                match #call {
                    #allow
                    Ok(#value) => { #then }
                    Err(error) => { #log #error }
                }
            },
            false,
        ))
    }

    /// Whether `path` is what a plugin node gives, e.g. `example.shout`.
    pub(super) fn is_plugin_variable(&self, path: &str) -> bool {
        self.registry.iter().any(|node_type| {
            !node_type.id.starts_with("core.") && node_type.provides.iter().any(|v| v.name == path)
        })
    }
}

/// The local holding what a plugin node gives: `example.shout` → `plugin_example_shout`.
/// The plugin host allows only lower-case names with `_` around the `.`.
pub(super) fn plugin_result(variable: &str) -> proc_macro2::Ident {
    format_ident!("plugin_{}", variable.replace('.', "_"))
}
