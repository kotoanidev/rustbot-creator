//! The variables of a graph and the options of its command, as Rust names and values.

use std::fmt::Write as _;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::registry::{CommandOption, DataType};

/// The local holding a variable: `user.name` → `user_name`. Paths are validated against the
/// registry's fixed field names, so they are always identifiers. An option is named by its
/// position, `option.target.name` → `option_0_name`, since option names are free text.
pub(super) fn ident(path: &str, options: &[CommandOption]) -> proc_macro2::Ident {
    if let Some((ix, _, field)) = option_path(path, options) {
        return match field {
            Some(field) => format_ident!("option_{ix}_{field}"),
            None => format_ident!("option_{ix}"),
        };
    }
    if let Some(field) = path.strip_prefix("field.") {
        return field_ident(field);
    }
    format_ident!("{}", path.replace('.', "_"))
}

/// A form field's value in generated code (D-114): `field_<name>`, bound where the form was
/// sent. What Discord takes in a name and Rust does not, such as `-` or `²`, is written as
/// its number, so `a-b` and `a_b` are two names.
pub(super) fn field_ident(name: &str) -> proc_macro2::Ident {
    let mut ident = "field_".to_owned();
    for c in name.chars() {
        if syn::parse_str::<syn::Ident>(&format!("field_{c}")).is_ok() {
            ident.push(c);
        } else {
            let _ = write!(ident, "_{:x}", u32::from(c));
        }
    }
    format_ident!("{ident}")
}

/// `option.<name>[.<field>]` as the option's position, the option and the field.
pub(super) fn option_path<'a, 'p>(
    path: &'p str,
    options: &'a [CommandOption],
) -> Option<(usize, &'a CommandOption, Option<&'p str>)> {
    let rest = path.strip_prefix("option.")?;
    let (name, field) = rest
        .split_once('.')
        .map_or((rest, None), |(name, field)| (name, Some(field)));
    let ix = options.iter().position(|option| option.name == name)?;
    Some((ix, &options[ix], field))
}

/// `.option(…)` adding an option to the command's definition (D-076).
pub(super) fn option_builder(option: &CommandOption) -> TokenStream {
    let builder = match option.ty {
        DataType::Text => quote!(SlashCommandStringOption),
        DataType::Number => quote!(SlashCommandNumberOption),
        DataType::Bool => quote!(SlashCommandBooleanOption),
        DataType::User => quote!(SlashCommandUserOption),
        DataType::Channel => quote!(SlashCommandChannelOption),
        DataType::Role => quote!(SlashCommandRoleOption),
        DataType::Server => unreachable!("validation refuses server options"),
    };
    let (name, description, required) = (&option.name, &option.description, option.required);
    quote!(.option(djs_rs::builders::#builder::new(#name, #description).required(#required)))
}

/// An option's value as text; empty when an optional option is not filled in.
fn option_value(option: &CommandOption, field: Option<&str>) -> TokenStream {
    let name = &option.name;
    let unknown = || unreachable!("validation only lets known fields through, not {field:?}");
    match (option.ty, field) {
        (DataType::Text, None) => quote!(cmd.get_string(#name).unwrap_or_default()),
        (DataType::Number, None) => {
            quote!(cmd.get_number(#name).map(|n| n.to_string()).unwrap_or_default())
        }
        (DataType::Bool, None) => {
            quote!(cmd.get_boolean(#name).map(|b| b.to_string()).unwrap_or_default())
        }
        (DataType::User, Some(field)) => {
            let value = match field {
                "id" => quote!(user.id.to_string()),
                "username" => quote!(user.username.to_string()),
                "display_name" => quote!(user.display_name().to_string()),
                "mention" => quote!(djs_rs::formatters::user_mention(user.id).to_string()),
                // What people see in the chat: nickname, then display name (D-054).
                "name" => quote! {
                    cmd.get_member(#name)
                        .and_then(|(_, member)| member.member.nick.as_deref())
                        .unwrap_or_else(|| user.display_name())
                        .to_string()
                },
                _ => unknown(),
            };
            quote!(cmd.get_user(#name).map(|user| #value).unwrap_or_default())
        }
        (DataType::Channel, Some(field)) => {
            let value = match field {
                "id" => quote!(channel.id.to_string()),
                "name" => quote!(channel.name.as_deref().unwrap_or_default().to_string()),
                "mention" => quote!(djs_rs::formatters::channel_mention(channel.id).to_string()),
                _ => unknown(),
            };
            quote!(cmd.get_channel(#name).map(|channel| #value).unwrap_or_default())
        }
        (DataType::Role, Some(field)) => {
            let value = match field {
                "id" => quote!(role.id.to_string()),
                "name" => quote!(role.name.to_string()),
                "mention" => quote!(djs_rs::formatters::role_mention(role.id).to_string()),
                _ => unknown(),
            };
            quote!(cmd.get_role(#name).map(|role| #value).unwrap_or_default())
        }
        _ => unknown(),
    }
}

/// The `let` that computes a variable from the interaction (D-053, D-054).
pub(super) fn binding(path: &str, options: &[CommandOption]) -> TokenStream {
    let name = ident(path, options);
    if let Some((_, option, field)) = option_path(path, options) {
        let value = option_value(option, field);
        return quote!(let #name = #value;);
    }
    let value = match path {
        "user.id" => quote!(author.id),
        "user.username" => quote!(&author.username),
        "user.display_name" => quote!(author.display_name()),
        // What people see in the chat: nickname, then display name, then username.
        "user.name" => quote! {
            interaction.member
                .as_ref()
                .and_then(|member| member.member.nick.as_deref())
                .unwrap_or_else(|| author.display_name())
        },
        "user.mention" => quote!(djs_rs::formatters::user_mention(author.id)),
        "channel.id" => quote!(
            interaction
                .channel_id
                .map(|id| id.to_string())
                .unwrap_or_default()
        ),
        "channel.name" => quote! {
            interaction.channel.as_ref().and_then(|channel| channel.name.as_deref()).unwrap_or_default()
        },
        "channel.mention" => quote! {
            interaction.channel_id
                .map(|id| djs_rs::formatters::channel_mention(id).to_string())
                .unwrap_or_default()
        },
        "server.id" => quote!(
            interaction
                .guild_id
                .map(|id| id.to_string())
                .unwrap_or_default()
        ),
        "server.name" => quote! {
            match interaction.guild_id {
                Some(id) => ctx.guilds().fetch(id).await?.name.to_string(),
                None => String::new(),
            }
        },
        other => unreachable!("validation only lets known variables through, not {other}"),
    };
    quote!(let #name = #value;)
}

#[cfg(test)]
mod tests {
    use super::field_ident;

    #[test]
    fn a_field_s_name_is_rust_s() {
        for (name, ident) in [
            ("reason", "field_reason"),
            ("a_b", "field_a_b"),
            ("a-b", "field_a_2db"),
            ("powód", "field_powód"),
            ("m²", "field_m_b2"),
        ] {
            assert_eq!(field_ident(name), ident);
        }
    }
}
