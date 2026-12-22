//! What a graph does on the server: moderation, roles, channels and threads.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::NodeId;
use rustbot_core::registry::is_id;
use rustbot_core::template::{self, is_literal};

use crate::Error;

use super::variables::option_path;
use super::{Body, bound, text, uses};

impl Body<'_> {
    /// A moderation action, then "then" or, on failure, "error" (D-082).
    pub(super) fn moderate(&mut self, id: &NodeId) -> Result<(TokenStream, bool), Error> {
        self.interaction = true;
        let action = self.action(id);
        self.fallible(id, &action)
    }

    /// `action`, which may fail with `?`, then "then" or, on failure, "error" (D-082).
    pub(super) fn fallible(
        &mut self,
        id: &NodeId,
        action: &TokenStream,
    ) -> Result<(TokenStream, bool), Error> {
        let error = self.after(id, "error")?;
        if error.is_empty() {
            // A failure ends the handler, and djs-rs logs it (D-082).
            return Ok((quote!({ #action }), true));
        }
        let then = self.after(id, "then")?;
        let log = self.log();
        let handle = if then.is_empty() {
            quote!(if let Err(error) = result { #log #error })
        } else {
            quote! {
                match result {
                    Ok(()) => { #then }
                    Err(error) => { #log #error }
                }
            }
        };
        let attempt = attempt(&quote!(#action Ok(())));
        Ok((
            quote! {
                #attempt
                #handle
            },
            false,
        ))
    }

    /// A moderation action's call to Discord, which `?` ends on failure (D-073, D-082).
    fn action(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        let user = self.user_id(text(graph, id, "user"));
        let reason = self.reason(text(graph, id, "reason"));
        let call = match graph.nodes[id].kind.as_str() {
            "core.ban" => {
                let seconds: u32 = match text(graph, id, "delete_messages") {
                    "hour" => 3_600,
                    "day" => 86_400,
                    "week" => 604_800,
                    _ => 0,
                };
                let ban = if seconds == 0 {
                    quote!(djs_rs::model::rest::CreateGuildBan::default())
                } else {
                    quote! {{
                        let mut ban = djs_rs::model::rest::CreateGuildBan::default();
                        ban.delete_message_seconds = Some(#seconds);
                        ban
                    }}
                };
                quote!(members.ban(user, &#ban, #reason))
            }
            "core.kick" => quote!(members.kick(user, #reason)),
            // Empty: back to the user's own name.
            "core.set_nickname" => {
                let template = text(graph, id, "nickname");
                let nickname = self.reason(template.trim());
                // A template may come out empty, which also means the user's own name.
                let nickname = if is_literal(template) {
                    nickname
                } else {
                    quote!(#nickname.filter(|nickname| !nickname.trim().is_empty()))
                };
                quote!(members.set_nickname(user, #nickname, #reason))
            }
            "core.timeout" => {
                let minutes = self.template(text(graph, id, "minutes"), false);
                // Discord's longest timeout, as `core.timeout` allows (D-084).
                // One expression, not a block: a reason from a template is a temporary that
                // must live until the call is awaited.
                quote! {
                    members.timeout(
                        user,
                        Some(djs_rs::model::util::Timestamp::from_unix_micros(
                            djs_rs::model::util::Timestamp::now().as_unix_micros()
                                + (#minutes
                                    .trim()
                                    .parse::<f64>()
                                    .ok()
                                    .filter(|minutes| *minutes > 0.0 && *minutes <= 40_320.0)
                                    .ok_or(
                                        "a timeout is more than 0 and at most 40320 minutes (28 days)",
                                    )?
                                    * 60_000_000.0) as i64,
                        )),
                        #reason,
                    )
                }
            }
            kind @ ("core.add_role" | "core.remove_role") => {
                let role = self.role_id(text(graph, id, "role"));
                let method = format_ident!("{}", kind.trim_start_matches("core."));
                quote!(members.#method(user, #role, #reason))
            }
            other => unreachable!("{other} is not a moderation action"),
        };
        let guild = self.guild_id();
        quote! {
            let members = ctx.members(#guild);
            let user = #user;
            #call.await?;
        }
    }

    /// "Create channel", "Create thread" or "Create role" (D-119), which may fail like an
    /// action (D-082). What it made is `created_…` after "then" (D-120).
    pub(super) fn create(&mut self, id: &NodeId) -> Result<(TokenStream, bool), Error> {
        let graph = &self.file.graph;
        let name = self.template(text(graph, id, "name"), false);
        let reason = self.reason(text(graph, id, "reason"));
        let (var, made) = match graph.nodes[id].kind.as_str() {
            "core.create_channel" => ("created_channel", self.create_channel(id, &name, &reason)),
            "core.create_thread" => {
                let made = match text(graph, id, "message") {
                    "channel" => {
                        let channel = self.channel(text(graph, id, "channel"));
                        quote! {
                            ctx.threads(#channel)
                                .create(
                                    &djs_rs::model::rest::StartThreadWithoutMessage::new(
                                        #name,
                                        djs_rs::model::channel::ChannelType::PublicThread,
                                    ),
                                    #reason,
                                )
                                .await?
                        }
                    }
                    which => {
                        let target = self.message_target(which);
                        quote! {{
                            // Not `message`, which the name may read.
                            let (channel, message_id) = #target;
                            ctx.messages(channel)
                                .start_thread(
                                    message_id,
                                    &djs_rs::model::rest::StartThreadFromMessage::new(#name),
                                    #reason,
                                )
                                .await?
                        }}
                    }
                };
                ("created_thread", made)
            }
            "core.create_role" => {
                let guild = self.guild_id();
                let color = text(graph, id, "color").trim();
                let colors = |color: TokenStream| {
                    quote! {
                        body.colors = Some(djs_rs::model::guild::RoleColors {
                            primary_color: #color,
                            secondary_color: None,
                            tertiary_color: None,
                        });
                    }
                };
                let color = if let Some(hex) = color.strip_prefix('#').filter(|_| is_literal(color))
                {
                    let value = u32::from_str_radix(hex, 16).expect("validated colour");
                    colors(quote!(#value))
                } else if color.is_empty() {
                    TokenStream::new()
                } else {
                    let value = self.template(color, false);
                    let set = colors(quote!(color));
                    quote! {
                        if let Ok(color) = u32::from_str_radix(#value.trim().trim_start_matches('#'), 16)
                            && color <= 0xFF_FFFF
                        {
                            #set
                        }
                    }
                };
                let made = quote! {{
                    let guild = #guild;
                    let mut body = djs_rs::model::rest::CreateGuildRole::default();
                    body.name = Some(#name.into());
                    #color
                    ctx.roles(guild).create(&body, #reason).await?
                }};
                ("created_role", made)
            }
            other => unreachable!("{other} creates nothing"),
        };
        let then = self.after(id, "then")?;
        let error = self.after(id, "error")?;
        let (allow, bind) = bound(&then, &format_ident!("{var}"));
        if error.is_empty() {
            // A failure ends the handler, and djs-rs logs it (D-082).
            return Ok((quote!(#allow let #bind = #made; #then), false));
        }
        let log = self.log();
        let attempt = attempt(&quote!(Ok(#made)));
        Ok((
            quote! {
                #attempt
                match result {
                    #allow
                    Ok(#bind) => { #then }
                    Err(error) => { #log #error }
                }
            },
            false,
        ))
    }

    /// The text channel of "Create channel" (D-119), private to a user, a role and the bot
    /// if chosen (D-121).
    pub(super) fn create_channel(
        &mut self,
        id: &NodeId,
        name: &TokenStream,
        reason: &TokenStream,
    ) -> TokenStream {
        let graph = &self.file.graph;
        let guild = self.guild_id();
        let mut steps = Vec::new();
        let category = text(graph, id, "category");
        if !category.is_empty() {
            let category = self.channel(category);
            steps.push(quote!(body.parent_id = Some(#category);));
        }
        if text(graph, id, "visibility") == "private" {
            let permissions = quote!(djs_rs::model::permissions::Permissions);
            let see = quote! {
                #permissions::VIEW_CHANNEL
                    | #permissions::SEND_MESSAGES
                    | #permissions::READ_MESSAGE_HISTORY
            };
            let overwrite = quote!(djs_rs::model::channel::Overwrite);
            let mut overwrites = vec![
                // The @everyone role has the server's ID.
                quote! {
                    #overwrite::role(
                        djs_rs::model::id::RoleId::new(guild.get()),
                        #permissions::empty(),
                        #permissions::VIEW_CHANNEL,
                    )
                },
                // The bot must still see the channel to write in it.
                quote!(#overwrite::member(ctx.rest().get_current_user().await?.id, #see, #permissions::empty())),
            ];
            let user = text(graph, id, "user");
            if !user.is_empty() {
                let user = self.user_id(user);
                overwrites.push(quote!(#overwrite::member(#user, #see, #permissions::empty())));
            }
            let role = text(graph, id, "role");
            if !role.is_empty() {
                let role = self.role_id(role);
                overwrites.push(quote!(#overwrite::role(#role, #see, #permissions::empty())));
            }
            steps.push(quote!(body.permission_overwrites = Vec::from([#(#overwrites),*]);));
        }
        let mutable = (!steps.is_empty()).then(|| quote!(mut));
        quote! {{
            let guild = #guild;
            let #mutable body = djs_rs::model::rest::CreateGuildChannel::new(#name);
            #(#steps)*
            ctx.guild_channels(guild).create(&body, #reason).await?
        }}
    }

    /// "Delete channel", "Delete role" or "Add to thread" (D-119), which `?` ends on
    /// failure.
    pub(super) fn manage(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        match graph.nodes[id].kind.as_str() {
            "core.delete_channel" => {
                let channel = self.channel(text(graph, id, "channel"));
                let reason = self.reason(text(graph, id, "reason"));
                quote!(ctx.channels().delete(#channel, #reason).await?;)
            }
            "core.delete_role" => {
                let guild = self.guild_id();
                let role = self.role_id(text(graph, id, "role"));
                let reason = self.reason(text(graph, id, "reason"));
                quote!(ctx.roles(#guild).delete(#role, #reason).await?;)
            }
            "core.add_to_thread" => {
                let thread = self.channel(text(graph, id, "thread"));
                let user = self.user_id(text(graph, id, "user"));
                quote!(ctx.thread_members(#thread).add(#user).await?;)
            }
            other => unreachable!("{other} is not a managing action"),
        }
    }

    /// A user field's member data on this server, an `Option<&InteractionMember>`.
    pub(super) fn member(&mut self, user: &str) -> TokenStream {
        if user == "user" {
            self.interaction = true;
            return quote!(interaction.member.as_ref());
        }
        let (_, option, _) = option_path(user, self.options).expect("validated variable");
        let name = &option.name;
        quote!(cmd.get_member(#name).map(|(_, member)| member))
    }

    /// An audit log reason, an `Option<&str>`; none when the field is empty.
    fn reason(&mut self, reason: &str) -> TokenStream {
        match reason {
            "" => quote!(None),
            reason => {
                let literal = is_literal(reason);
                let reason = self.template(reason, false);
                if literal {
                    quote!(Some(#reason))
                } else {
                    quote!(Some(#reason).as_deref())
                }
            }
        }
    }

    /// A user field's roles, an `Option<&Vec<RoleId>>`.
    pub(super) fn roles(&mut self, user: &str) -> TokenStream {
        match (self.event, user) {
            (Some(event), _) => event.roles(),
            (None, "user") => {
                self.interaction = true;
                quote!(
                    interaction
                        .member
                        .as_ref()
                        .map(|member| &member.member.roles)
                )
            }
            (None, option) => {
                let (_, option, _) = option_path(option, self.options).expect("validated variable");
                let name = &option.name;
                quote!(cmd.get_member(#name).map(|(_, member)| &member.member.roles))
            }
        }
    }

    /// A role field's role, a `RoleId`, which `?` ends on when a role option is not given.
    pub(super) fn role_id(&self, role: &str) -> TokenStream {
        if is_id(role) {
            let id: u64 = role.parse().expect("validated ID");
            return quote!(djs_rs::model::id::RoleId::new(#id));
        }
        if role == "created_role" {
            return quote!(created_role.id);
        }
        let (_, option, _) = option_path(role, self.options).expect("validated variable");
        let (name, missing) = (
            &option.name,
            format!("the option {} was not given", option.name),
        );
        quote!(cmd.get_role(#name).map(|role| role.id).ok_or(#missing)?)
    }

    /// A role field's role, an `Option<RoleId>`: a fixed ID, a role option (D-080) or the
    /// role created before (D-120).
    pub(super) fn role(&self, role: &str) -> TokenStream {
        if is_id(role) {
            let id: u64 = role.parse().expect("validated ID");
            return quote!(Some(djs_rs::model::id::RoleId::new(#id)));
        }
        if role == "created_role" {
            return quote!(Some(created_role.id));
        }
        let (_, option, _) = option_path(role, self.options).expect("validated variable");
        let name = &option.name;
        quote!(cmd.get_role(#name).map(|role| role.id))
    }

    /// A channel field's channel, a `ChannelId`: the command's, an option, or an ID (D-088).
    pub(super) fn channel(&mut self, channel: &str) -> TokenStream {
        if let (Some(event), "channel") = (self.event, channel) {
            return event.channel_id();
        }
        if channel == "channel" {
            self.interaction = true;
            return quote!(interaction.channel_id.ok_or("the command has no channel")?);
        }
        if is_id(channel) {
            let id: u64 = channel.parse().expect("validated ID");
            return quote!(djs_rs::model::id::ChannelId::new(#id));
        }
        if matches!(channel, "created_channel" | "created_thread") {
            let made = format_ident!("{channel}");
            return quote!(#made.id());
        }
        let (_, option, _) = option_path(channel, self.options).expect("validated variable");
        let (name, missing) = (
            &option.name,
            format!("the option {} was not given", option.name),
        );
        quote!(cmd.get_channel(#name).map(|channel| channel.id).ok_or(#missing)?)
    }

    /// This run's server, a `GuildId`, or an error outside a server.
    pub(super) fn guild_id(&mut self) -> TokenStream {
        if let Some(event) = self.event {
            let guild = event.guild_id();
            return quote!(#guild.ok_or("the event did not come from a server")?);
        }
        self.interaction = true;
        quote!(
            interaction
                .guild_id
                .ok_or("the command was not used on a server")?
        )
    }

    /// The ID of the user who started this: the command's author, the event's user, or the
    /// clicker in a click's handler; a `UserId`.
    pub(super) fn author_id(&mut self) -> TokenStream {
        if let Some(event) = self.event {
            return event.user_id();
        }
        self.interaction = true;
        quote!(
            interaction
                .author()
                .map(|user| user.id)
                .ok_or("the command has no user")?
        )
    }

    /// A `Duration` of `value` units of `unit` seconds, at most `max` units: a click's wait
    /// in minutes (D-097), or "Wait" in seconds (D-102).
    pub(super) fn duration(&mut self, value: &str, unit: u32, max: f64) -> TokenStream {
        if is_literal(value) {
            let seconds = template::number(value).expect("validated number") * f64::from(unit);
            return quote!(std::time::Duration::from_secs_f64(#seconds));
        }
        let value = self.template(value, false);
        let error = format!("a wait is more than 0 and at most {max} units of {unit} seconds");
        let scale = (unit != 1).then(|| {
            let unit = f64::from(unit);
            quote!(* #unit)
        });
        quote! {
            std::time::Duration::from_secs_f64(
                #value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| *value > 0.0 && *value <= #max)
                    .ok_or(#error)?
                    #scale,
            )
        }
    }
}

/// `result`, from `body` run in an `async` block so its `?` stops only the block (D-082).
/// A future must be `Send`, and one borrowing the `last_sent` cell is not, so the block
/// reads a copy; nothing in it sends a message.
pub(super) fn attempt(body: &TokenStream) -> TokenStream {
    let (copy, cell) = if uses(body, "last_sent") {
        (
            quote!(let sent_before = last_sent.get();),
            quote!(let last_sent = std::cell::Cell::new(sent_before);),
        )
    } else {
        (TokenStream::new(), TokenStream::new())
    };
    quote! {
        #copy
        let result: Result<_, Box<dyn std::error::Error + Send + Sync>> = async {
            #cell
            #body
        }
        .await;
    }
}
