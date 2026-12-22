//! Conditions, templates and memory (D-047, D-106–D-109).

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::registry::CommandOption;
use rustbot_core::template::{self, Segment, is_literal};
use rustbot_core::{MemoryScope, MemoryType, MemoryVar, NodeId};

use crate::Error;

use super::code::plugin_result;
use super::messages::is_mention;
use super::variables::{ident, option_path};
use super::{Body, text, uses};

impl Body<'_> {
    /// A condition node's test, a `bool` (D-077).
    pub(super) fn condition(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        match graph.nodes[id].kind.as_str() {
            "core.has_permission" => {
                let member = self.member(text(graph, id, "user"));
                let flag = format_ident!("{}", text(graph, id, "permission").to_uppercase());
                // Administrators have every permission.
                quote! {
                    #member.is_some_and(|member| member.permissions.intersects(
                        djs_rs::model::permissions::Permissions::#flag
                            | djs_rs::model::permissions::Permissions::ADMINISTRATOR,
                    ))
                }
            }
            "core.has_role" => {
                let roles = self.roles(text(graph, id, "user"));
                let role = self.role(text(graph, id, "role"));
                quote!(#roles.zip(#role).is_some_and(|(roles, role)| roles.contains(&role)))
            }
            "core.compare" => {
                let left = self.template(text(graph, id, "left"), false);
                let right = self.template(text(graph, id, "right"), false);
                // Letter case does not matter (D-081); numbers compare as numbers.
                let number = |op: TokenStream| {
                    quote! {
                        #left.trim().parse::<f64>().ok()
                            .zip(#right.trim().parse::<f64>().ok())
                            .is_some_and(|(left, right)| left #op right)
                    }
                };
                match text(graph, id, "operator") {
                    "equals" => quote!(#left.to_lowercase() == #right.to_lowercase()),
                    "not_equals" => quote!(#left.to_lowercase() != #right.to_lowercase()),
                    "contains" => quote!(#left.to_lowercase().contains(&#right.to_lowercase())),
                    "greater" => number(quote!(>)),
                    "less" => number(quote!(<)),
                    other => {
                        unreachable!("validation only lets known operators through, not {other}")
                    }
                }
            }
            other => unreachable!("{other} is not a condition"),
        }
    }

    /// "Random number" (D-213): `random`, a whole number from `min` to `max` either way
    /// round, as an `f64` like every number.
    pub(super) fn random(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        let (min, max) = (text(graph, id, "min"), text(graph, id, "max"));
        let (min, max) = (self.number(min), self.number(max));
        quote! {
            #[allow(unused_variables)]
            let random = {
                let (a, b): (f64, f64) = (#min, #max);
                fastrand::i64((a.min(b).round() as i64)..=(a.max(b).round() as i64)) as f64
            };
        }
    }

    /// "Cooldown" (D-213): the time of the last "then" is kept in the variable, as Unix
    /// seconds; `cooldown` is the whole minutes left.
    pub(super) fn cooldown(&mut self, id: &NodeId) -> Result<TokenStream, Error> {
        let graph = &self.file.graph;
        let var = self.memory_var(text(graph, id, "variable"));
        let user = match text(graph, id, "user") {
            "" => "user",
            user => user,
        };
        let key = self.memory_key(&var, user);
        let minutes = self.number(text(graph, id, "minutes"));
        let name = &var.name;
        let then = self.after(id, "then")?;
        let waiting = self.after(id, "waiting")?;
        Ok(quote! {
            let cooldown_key: &str = #key;
            let cooldown_now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |since| since.as_secs_f64())
                .floor();
            let cooldown_last: f64 = crate::memory::read(#name, cooldown_key, "0")
                .parse()
                .unwrap_or(0.0);
            #[allow(unused_variables)]
            let cooldown = ((cooldown_last + #minutes * 60.0 - cooldown_now) / 60.0)
                .ceil()
                .max(0.0);
            if cooldown <= 0.0 {
                crate::memory::set(#name, cooldown_key, crate::memory::number(cooldown_now))?;
                #then
            } else {
                #waiting
            }
        })
    }

    /// "Ranking" (D-122): `ranking`, the top users of a number variable as lines, if a
    /// node after it reads it; then what follows.
    pub(super) fn ranking(&mut self, id: &NodeId) -> Result<TokenStream, Error> {
        let then = self.after(id, "then")?;
        if !uses(&then, "ranking") {
            return Ok(then);
        }
        let graph = &self.file.graph;
        let var = self.memory_var(text(graph, id, "variable"));
        // Keys are a user's ID, or `server:user` on each server (C-026).
        let prefix = match var.scope {
            MemoryScope::User => quote!(""),
            MemoryScope::Member => {
                let guild = self.guild_id();
                quote!(&format!("{}:", #guild))
            }
            MemoryScope::Global | MemoryScope::Server => {
                unreachable!("validated: a ranking is of a variable per user")
            }
        };
        let count = match text(graph, id, "count") {
            count if count.trim().is_empty() => quote!(10),
            count => {
                let count = self.number(count);
                quote!(#count as usize)
            }
        };
        let name = &var.name;
        Ok(quote! {
            let ranking = crate::memory::ranking(#name, #prefix, #count);
            #then
        })
    }

    /// `{memory.<name>}`, or `{memory.<name>.<user variable>}` for another user, as text.
    fn memory_read(&mut self, path: &[String]) -> TokenStream {
        let var = self.memory_var(&path[1]);
        let user = if path.len() > 2 {
            path[2..].join(".")
        } else {
            "user".to_owned()
        };
        let key = self.memory_key(&var, &user);
        let (name, start) = (&var.name, var.start());
        quote!(crate::memory::read(#name, #key, #start))
    }

    fn memory_var(&self, name: &str) -> MemoryVar {
        self.memory
            .iter()
            .find(|var| var.name == name)
            .cloned()
            .expect("validated memory variable")
    }

    /// The key of `var`'s value, a `&str`, for `user` (a user variable) and this run's
    /// server (C-026): empty for a global variable, else the server's ID, the user's, or
    /// both as `server:user`.
    fn memory_key(&mut self, var: &MemoryVar, user: &str) -> TokenStream {
        match var.scope {
            MemoryScope::Global => quote!(""),
            MemoryScope::Server => {
                let guild = self.guild_id();
                quote!(&#guild.to_string())
            }
            MemoryScope::User => {
                let user = self.user_id(user);
                quote!(&#user.to_string())
            }
            MemoryScope::Member => {
                let guild = self.guild_id();
                let user = self.user_id(user);
                quote!(&format!("{}:{}", #guild, #user))
            }
        }
    }

    /// "Set", "Change by" or "Reset" on a memory variable (D-108).
    pub(super) fn memory_action(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        let var = self.memory_var(text(graph, id, "variable"));
        let user = match text(graph, id, "user") {
            "" => "user",
            user => user,
        };
        let key = self.memory_key(&var, user);
        let name = &var.name;
        match graph.nodes[id].kind.as_str() {
            "core.memory_set" => {
                let template = text(graph, id, "value");
                let value = match var.ty {
                    MemoryType::Number => {
                        let number = self.number(template);
                        quote!(crate::memory::number(#number))
                    }
                    MemoryType::Text => {
                        let value = self.template(template, false);
                        let owned = is_literal(template).then(|| quote!(.to_owned()));
                        quote!(serde_json::Value::String(#value #owned))
                    }
                };
                quote!(crate::memory::set(#name, #key, #value)?;)
            }
            "core.memory_change" => {
                let amount = self.number(text(graph, id, "amount"));
                let start = template::number(var.start()).unwrap_or(0.0);
                quote!(crate::memory::change(#name, #key, #amount, #start)?;)
            }
            "core.memory_reset" => quote!(crate::memory::reset(#name, #key)?;),
            other => unreachable!("{other} is not a memory action"),
        }
    }

    /// A number field as an `f64`: typed in, or from a template when the bot runs.
    pub(super) fn number(&mut self, template: &str) -> TokenStream {
        if is_literal(template) {
            let number = template::number(template).expect("validated number");
            return quote!(#number);
        }
        let value = self.template(template, false);
        quote! {
            #value
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
                .ok_or("a value meant to be a number is not one")?
        }
    }

    /// A user field's user, a `UserId`: who started this (the command's author, the event's
    /// user, or the clicker) or a user option.
    pub(super) fn user_id(&mut self, user: &str) -> TokenStream {
        if user == "user" {
            return self.author_id();
        }
        let (_, option, _) = option_path(user, self.options).expect("validated variable");
        let (name, missing) = (
            &option.name,
            format!("the option {} was not given", option.name),
        );
        quote!(cmd.get_user(#name).map(|user| user.id).ok_or(#missing)?)
    }

    /// A template as a Rust expression. Memory variables are read where they are used, so
    /// a change made earlier in the run shows (D-108), and what nodes made is read from
    /// what they made (D-120, D-122).
    pub(super) fn template(&mut self, text: &str, quiet: bool) -> TokenStream {
        let mut local = BTreeMap::new();
        for segment in template::parse(text).expect("validated templates parse") {
            let Segment::Var(path) = segment else {
                continue;
            };
            if path.first().is_some_and(|first| first == "memory") {
                let read = self.memory_read(&path);
                local.insert(path.join("."), read);
            } else if let Some(value) = made(&path.join(".")) {
                local.insert(path.join("."), value);
            } else if self.is_plugin_variable(&path.join(".")) {
                let result = plugin_result(&path.join("."));
                local.insert(path.join("."), quote!(#result));
            }
        }
        template_expr(text, self.options, quiet, &mut self.vars, &local)
    }
}

/// A template as a Rust expression: a string literal, or `format!` with one argument per
/// variable. Literal braces are doubled, so the text can never become a format directive.
fn template_expr(
    text: &str,
    options: &[CommandOption],
    quiet: bool,
    vars: &mut BTreeSet<String>,
    local: &BTreeMap<String, TokenStream>,
) -> TokenStream {
    let segments = template::parse(text).expect("validated templates parse");
    let mut format = String::new();
    // The text alone, with `{{` as the brace it stands for.
    let mut plain = String::new();
    let mut args = Vec::new();
    for segment in segments {
        match segment {
            Segment::Text(s) => {
                format.push_str(&s.replace('{', "{{").replace('}', "}}"));
                plain.push_str(&s);
            }
            Segment::Var(path) => {
                let path = path.join(".");
                format.push_str("{}");
                // Read where it is used, not bound at the top.
                if let Some(read) = local.get(&path) {
                    args.push(if quiet && !is_mention(&path, options) {
                        quote!(quiet(&#read))
                    } else {
                        read.clone()
                    });
                    continue;
                }
                let var = ident(&path, options);
                // Mentions are `<@id>` built by the bot, and must stay intact to notify.
                args.push(if quiet && !is_mention(&path, options) {
                    quote!(quiet(&#var))
                } else {
                    quote!(#var)
                });
                // A form's fields are bound where it was sent, not at the top.
                if !path.starts_with("field.") {
                    vars.insert(path);
                }
            }
        }
    }
    match args.as_slice() {
        [] => quote!(#plain),
        // Only a variable: its text, without a format! that clippy calls useless.
        [only] if format == "{}" => quote!(#only.to_string()),
        _ => quote!(format!(#format, #(#args),*)),
    }
}

/// A variable read from what a node before made (D-120, D-122): `ranking`, or a field of
/// `created_channel`, `created_thread` or `created_role`.
pub(super) fn made(path: &str) -> Option<TokenStream> {
    let (var, field) = path.split_once('.').unwrap_or((path, ""));
    let made = format_ident!("{var}");
    Some(match (var, field) {
        ("ranking", "") => quote!(ranking),
        ("random", "") => quote!(random),
        ("cooldown", "") => quote!(cooldown),
        ("created_channel" | "created_thread", "id") => quote!(#made.id()),
        ("created_channel" | "created_thread", "name") => {
            quote!(#made.name().unwrap_or_default())
        }
        ("created_channel" | "created_thread", "mention") => {
            quote!(djs_rs::formatters::channel_mention(#made.id()))
        }
        ("created_role", "id") => quote!(created_role.id),
        ("created_role", "name") => quote!(created_role.name),
        ("created_role", "mention") => quote!(djs_rs::formatters::role_mention(created_role.id)),
        ("code", function) if !function.is_empty() => {
            let result = format_ident!("code_{function}");
            quote!(#result)
        }
        _ => return None,
    })
}
