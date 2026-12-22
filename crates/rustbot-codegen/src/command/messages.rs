//! What a graph sends: messages, embeds, buttons, menus and forms, and the clicks on them
//! (D-087, D-097–D-100, D-111).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::NodeId;
use rustbot_core::registry::{
    Button, ButtonStyle, CommandOption, DataType, FormField, MenuOption, click_items,
    waits_for_click,
};
use rustbot_core::template::{self, Segment, is_literal};
use serde_json::Value;

use crate::Error;
use crate::event::Event;

use super::actions::attempt;
use super::variables::{field_ident, option_path};
use super::{Answer, Body, bound, route_name, text, uses, waits_unanswered};

impl Body<'_> {
    /// "Reply", "Send to a channel" or "Send a DM", with its buttons and menu (D-097–D-100).
    /// Clicks that "always work" go to a handler of their own; a click waited for continues
    /// here. The sent message is kept when a later node works on "the last one" (D-103).
    pub(super) fn message_node(&mut self, id: &NodeId) -> Result<(TokenStream, bool), Error> {
        let node = &self.file.graph.nodes[id];
        let has_components = !Button::list(node.props.get("buttons")).is_empty()
            || !MenuOption::list(node.props.get("menu")).is_empty();
        let clicks = !click_items(node).is_empty();
        let wait = clicks && waits_for_click(node);
        let only_author = clicks && node.props.get("only_author") == Some(&Value::Bool(true));
        // A DM may fail, e.g. when the user takes none; with "error" wired it is handled.
        let fallible = node.kind == "core.send_dm" && !self.next(id, "error").is_empty();
        let mut message = self.message(id);
        if has_components {
            message.extend(self.components(id, wait, only_author));
        }
        if clicks && !wait && !self.routes.contains(id) {
            self.routes.push(id.clone());
        }
        let keep_sent = wait || self.track_last;
        let send = self.send(id, message, keep_sent || fallible);
        let keep = self
            .track_last
            .then(|| quote!(last_sent.set(Some((sent.channel_id, sent.id)));));
        let waiting = if wait {
            self.wait_for_click(id, only_author)?
        } else {
            TokenStream::new()
        };
        if fallible {
            let then = self.after(id, "then")?;
            let error = self.after(id, "error")?;
            let log = self.log();
            let pattern = if keep_sent { quote!(sent) } else { quote!(_) };
            // All of it is tried, so a user option left out goes to "error" too.
            let attempt = attempt(&quote!(Ok(#send)));
            return Ok((
                quote! {
                    #attempt
                    match result {
                        Ok(#pattern) => { #keep #waiting #then }
                        Err(error) => { #log #error }
                    }
                },
                false,
            ));
        }
        if keep_sent {
            return Ok((quote!({ let sent = #send; #keep #waiting }), true));
        }
        Ok((send, true))
    }

    /// The call sending a message node's message: an expression giving the sent message
    /// if `want`, else a statement. A reply answers the click waited for, the message of
    /// "New message" (D-094) or the command, following up if it replied already (D-086).
    fn send(&mut self, id: &NodeId, mut message: TokenStream, want: bool) -> TokenStream {
        let graph = &self.file.graph;
        let end = (!want).then(|| quote!(;));
        if graph.nodes[id].kind == "core.send_dm" {
            let user = self.user_id(text(graph, id, "user"));
            return quote! {
                ctx.users()
                    .send(#user, djs_rs::model::rest::CreateMessage::default() #message)
                    .await? #end
            };
        }
        if graph.nodes[id].kind == "core.send_message" {
            let channel = self.channel(text(graph, id, "channel"));
            return quote! {
                ctx.messages(#channel)
                    .send(djs_rs::model::rest::CreateMessage::default() #message)
                    .await? #end
            };
        }
        let (target, replied) = match self.answer {
            Answer::Click => (quote!(click), quote!(click_replied)),
            Answer::Form => (quote!(form), quote!(form_replied)),
            Answer::Start if self.event.is_some() => {
                return quote! {
                    event
                        .reply(&ctx, djs_rs::model::rest::CreateMessage::default() #message)
                        .await? #end
                };
            }
            Answer::Start | Answer::Route => (quote!(cmd), quote!(replied)),
        };
        // Only the author sees it (D-086).
        if graph.nodes[id].props.get("private") == Some(&Value::Bool(true)) {
            message.extend(quote!(.ephemeral()));
        }
        let reply = quote! {
            #target.reply(
                &ctx,
                djs_rs::model::interaction::MessageCallbackData::default() #message,
            )
            .await?;
        };
        let fetch = want.then(|| quote!(#target.fetch_reply(&ctx).await?));
        if matches!(self.answer, Answer::Click | Answer::Form) || self.follow_ups {
            quote! {
                if #replied.replace(true) {
                    #target.follow_up(
                        &ctx,
                        djs_rs::model::rest::CreateFollowupMessage::default() #message,
                    )
                    .await? #end
                } else {
                    #reply
                    #fetch
                }
            }
        } else if want {
            quote!({ #reply #fetch })
        } else {
            reply
        }
    }

    /// A message's builder calls: its text with the mentions it may make (C-016), and its
    /// embed (D-087).
    fn message(&mut self, id: &NodeId) -> TokenStream {
        let file = self.file;
        let template = text(&file.graph, id, "content");
        let mut message = TokenStream::new();
        if !template.trim().is_empty() {
            let everyone = mentions_everyone(template);
            self.quiet |= everyone;
            let content = self.template(template, everyone);
            let event = self.event;
            let author = || event.map_or_else(|| quote!(author.id), Event::user_id);
            let mentions = allowed_mentions(template, self.options, everyone, &author);
            message.extend(quote!(.content(#content).allowed_mentions(#mentions)));
        }
        message.extend(self.embed(id));
        message
    }

    /// A message's `.embed(…)`, if it has a title or description (D-079, D-087). A field
    /// whose variables come out empty is left out, and so is a colour that is not one.
    fn embed(&mut self, id: &NodeId) -> Option<TokenStream> {
        let file = self.file;
        let field = |name| text(&file.graph, id, name);
        if field("embed_title").trim().is_empty() && field("embed_description").trim().is_empty() {
            return None;
        }
        let mut steps = Vec::new();
        for (name, method) in [
            ("embed_title", "title"),
            ("embed_description", "description"),
            ("embed_image", "image"),
            ("embed_footer", "footer"),
        ] {
            let template = field(name);
            if template.trim().is_empty() {
                continue;
            }
            let literal = is_literal(template);
            let value = self.template(template, false);
            let set = |value: TokenStream| {
                let method = format_ident!("{method}");
                if method == "footer" {
                    quote!(embed.footer(djs_rs::builders::EmbedFooterBuilder::new(#value)))
                } else {
                    quote!(embed.#method(#value))
                }
            };
            steps.push(if literal {
                let set = set(value);
                quote!(let embed = #set;)
            } else {
                let set = set(quote!(value));
                quote! {
                    let value = #value;
                    let embed = if value.is_empty() { embed } else { #set };
                }
            });
        }
        let color = field("embed_color").trim();
        if let Some(hex) = color.strip_prefix('#').filter(|_| is_literal(color)) {
            let color = u32::from_str_radix(hex, 16).expect("validated colour");
            steps.push(quote!(let embed = embed.color(#color);));
        } else if !color.is_empty() {
            let value = self.template(color, false);
            steps.push(quote! {
                let embed = match u32::from_str_radix(#value.trim().trim_start_matches('#'), 16) {
                    Ok(color) if color <= 0xFF_FFFF => embed.color(color),
                    _ => embed,
                };
            });
        }
        Some(quote! {
            .embed({
                let embed = djs_rs::builders::EmbedBuilder::new();
                #(#steps)*
                embed.build()?
            })
        })
    }

    /// `.components(…)`: a row of buttons and a row with the select menu (D-098, D-099).
    /// Waited-for clicks have the custom IDs `wait:<item>`; the others are routed (D-097).
    fn components(&mut self, id: &NodeId, wait: bool, only_author: bool) -> TokenStream {
        let node = &self.file.graph.nodes[id];
        let route = route_name(self.file, id);
        let author = (only_author && !wait).then(|| self.author_id());
        let custom_id = |item: &str| {
            if wait {
                let id = format!("wait:{item}");
                return quote!(#id);
            }
            let id = format!("{route}:{item}");
            author.as_ref().map_or_else(
                || quote!(#id),
                |author| quote!(format!("{}:{}", #id, #author)),
            )
        };
        let mut rows = Vec::new();
        let buttons = Button::list(node.props.get("buttons"));
        if !buttons.is_empty() {
            let buttons = buttons.iter().map(|button| {
                let make = match button.style {
                    ButtonStyle::Link => {
                        let url = button.url.trim();
                        quote!(link(#url))
                    }
                    style => {
                        let method = format_ident!(
                            "{}",
                            match style {
                                ButtonStyle::Primary => "primary",
                                ButtonStyle::Secondary => "secondary",
                                ButtonStyle::Success => "success",
                                _ => "danger",
                            }
                        );
                        let custom_id = custom_id(&button.id);
                        quote!(#method(#custom_id))
                    }
                };
                let label = &button.label;
                quote!(.component(djs_rs::builders::ButtonBuilder::#make.label(#label)))
            });
            rows.push(quote!(djs_rs::builders::ActionRowBuilder::new() #(#buttons)*));
        }
        let menu = MenuOption::list(node.props.get("menu"));
        if !menu.is_empty() {
            let custom_id = custom_id("menu");
            let placeholder = text(&self.file.graph, id, "menu_placeholder").trim();
            let placeholder = (!placeholder.is_empty()).then(|| quote!(.placeholder(#placeholder)));
            let options = menu.iter().map(|option| {
                let (label, value) = (&option.label, &option.id);
                quote!(.option(#label, #value))
            });
            rows.push(quote! {
                djs_rs::builders::ActionRowBuilder::new().component(
                    djs_rs::builders::StringSelectMenuBuilder::new(#custom_id)
                        #placeholder
                        #(#options)*
                )
            });
        }
        quote!(.components([#(#rows.build()?),*]))
    }

    /// Waits for a click on `sent` (D-097), then runs the clicked output, or "timeout".
    fn wait_for_click(&mut self, id: &NodeId, only_author: bool) -> Result<TokenStream, Error> {
        let duration = self.duration(text(&self.file.graph, id, "wait"), 60, 1440.0);
        let wait_for = if only_author {
            let allowed = self.author_id();
            let not_yours = self.not_yours(id, &quote!(next));
            quote! {
                let allowed = #allowed;
                let mut click = None;
                while let Some(next) = clicks.next().await {
                    if next.interaction().author().map(|user| user.id) != Some(allowed) {
                        #not_yours
                        continue;
                    }
                    click = Some(next);
                    break;
                }
            }
        } else {
            quote!(let click = clicks.next().await;)
        };
        let was = std::mem::replace(&mut self.answer, Answer::Click);
        let dispatch = self.dispatch(id, &quote!(click));
        self.answer = was;
        let dispatch = dispatch?;
        let item = (!dispatch.is_empty())
            .then(|| quote!(let item = click.custom_id.strip_prefix("wait:").unwrap_or_default();));
        let timeout = self.after(id, "timeout")?;
        let timeout = (!timeout.is_empty()).then(|| quote!(else { #timeout }));
        let answer = quote!(click.defer_update(&ctx).await?;);
        let clicked = if waits_unanswered(&dispatch, "click_replied") {
            quote!(#answer #item #dispatch)
        } else {
            quote! {
                let click_replied = std::cell::Cell::new(false);
                #item
                #dispatch
                // A click must be answered, or Discord says it failed.
                if !click_replied.get() {
                    #answer
                }
            }
        };
        Ok(quote! {
            let mut clicks = sent.component_collector(&ctx).time(#duration).build();
            #wait_for
            // The wait is over, and the buttons would do nothing now (C-024). An
            // ephemeral reply cannot be edited this way, and keeps them.
            let _ = ctx
                .messages(sent.channel_id)
                .edit(
                    sent.id,
                    &djs_rs::model::rest::EditMessage::default().components([]),
                )
                .await;
            if let Some(click) = click {
                #clicked
            } #timeout
        })
    }

    /// The branches of a message's clicks, by `item`, the clicked button or `menu`, and
    /// the option `target` picked. Nothing when no click leads anywhere.
    pub(super) fn dispatch(
        &mut self,
        id: &NodeId,
        target: &TokenStream,
    ) -> Result<TokenStream, Error> {
        let node = &self.file.graph.nodes[id];
        let buttons: Vec<String> = Button::list(node.props.get("buttons"))
            .into_iter()
            .filter(|button| button.style != ButtonStyle::Link)
            .map(|button| button.id)
            .collect();
        let options: Vec<String> = MenuOption::list(node.props.get("menu"))
            .into_iter()
            .map(|option| option.id)
            .collect();
        let mut arms = Vec::new();
        for button in &buttons {
            let body = self.after(id, button)?;
            if !body.is_empty() {
                arms.push(quote!(if item == #button { #body }));
            }
        }
        for option in &options {
            let body = self.after(id, option)?;
            if !body.is_empty() {
                arms.push(quote! {
                    if item == "menu"
                        && #target.values.first().is_some_and(|value| value.as_str() == #option)
                    {
                        #body
                    }
                });
            }
        }
        let mut code = TokenStream::new();
        for (ix, arm) in arms.into_iter().enumerate() {
            if ix > 0 {
                code.extend(quote!(else));
            }
            code.extend(arm);
        }
        Ok(code)
    }

    /// The answer to someone else's click when only the author may click (D-100): the
    /// form's text, privately, or nothing visible.
    pub(super) fn not_yours(&self, id: &NodeId, target: &TokenStream) -> TokenStream {
        let text = text(&self.file.graph, id, "not_yours").trim();
        if text.is_empty() {
            return quote!(#target.defer_update(&ctx).await?;);
        }
        quote! {
            #target.reply(
                &ctx,
                djs_rs::model::interaction::MessageCallbackData::default()
                    .content(#text)
                    .allowed_mentions(djs_rs::model::message::AllowedMentions::default())
                    .ephemeral(),
            )
            .await?;
        }
    }

    /// Shows a form (D-111-D-114) as the answer to the command or click, and waits for it:
    /// "then" with its fields as `field_<name>`, or "timeout".
    pub(super) fn show_form(&mut self, id: &NodeId) -> Result<TokenStream, Error> {
        let graph = &self.file.graph;
        let title = text(graph, id, "title").trim().to_owned();
        let custom_id = format!("form:{}", id.0);
        let fields = FormField::list(graph.nodes[id].props.get("fields"));
        let inputs = fields.iter().map(|field| {
            let (name, label) = (&field.name, field.label.trim());
            let make = if field.long {
                quote!(paragraph)
            } else {
                quote!(short)
            };
            let required = field.required;
            let placeholder = field.placeholder.trim();
            let placeholder = (!placeholder.is_empty()).then(|| quote!(.placeholder(#placeholder)));
            let min = FormField::length(&field.min)
                .flatten()
                .map(|n| quote!(.min_length(#n)));
            let max = FormField::length(&field.max)
                .flatten()
                .map(|n| quote!(.max_length(#n)));
            quote! {
                .label(
                    #label,
                    djs_rs::builders::TextInputBuilder::#make(#name)
                        .required(#required) #placeholder #min #max,
                )
            }
        });
        // A form opened from a click may be acknowledged quietly; one from a command
        // cannot, so a private "thinking" answer is made and deleted.
        let (target, replied, from_click) = match self.answer {
            Answer::Click => (quote!(click), Some(quote!(click_replied)), true),
            Answer::Route => (quote!(cmd), Some(quote!(replied)), true),
            Answer::Start => (quote!(cmd), None, false),
            Answer::Form => unreachable!("validated: a form is not the answer to a form"),
        };
        let mark = replied.map(|replied| quote!(#replied.set(true);));
        let wait = text(graph, id, "wait");
        let duration = if wait.trim().is_empty() {
            quote!(std::time::Duration::from_secs(900))
        } else {
            self.duration(wait, 60, 15.0)
        };
        let was = std::mem::replace(&mut self.answer, Answer::Form);
        let then = self.after(id, "then");
        self.answer = was;
        let then = then?;
        let timeout = self.after(id, "timeout")?;
        let bindings = fields.iter().filter_map(|field| {
            let var = field_ident(&field.name);
            let name = &field.name;
            let (allow, _) = bound(&then, &var);
            uses(&then, &var.to_string()).then(
                || quote!(#allow let #var = form.text_value(#name).unwrap_or_default().to_owned();),
            )
        });
        let ack = if from_click {
            quote!(form.defer_update(&ctx).await?;)
        } else {
            quote! {
                form.defer_reply(&ctx, djs_rs::model::message::MessageFlags::EPHEMERAL)
                    .await?;
                form.delete_reply(&ctx).await?;
            }
        };
        let timeout = (!timeout.is_empty()).then(|| quote!(else { #timeout }));
        Ok(quote! {
            let modal = djs_rs::builders::ModalBuilder::new(#custom_id, #title)
                #(#inputs)*
                .build()?;
            #target.show_modal(&ctx, modal).await?;
            #mark
            let sent = #target
                .await_modal_submit(&ctx, #duration)
                .filter(|submitted| submitted.custom_id == #custom_id)
                .await;
            if let Ok(form) = sent {
                let form_replied = std::cell::Cell::new(false);
                #(#bindings)*
                #then
                // A sent form must be answered, or Discord shows an error in it.
                if !form_replied.get() {
                    #ack
                }
            } #timeout
        })
    }

    /// "Add a reaction", "Pin", "Unpin" or "Edit message", on the event's message or the
    /// last one sent (D-102, D-103).
    pub(super) fn message_action(&mut self, id: &NodeId) -> TokenStream {
        let graph = &self.file.graph;
        let target = self.message_target(text(graph, id, "message"));
        let mut prepare = TokenStream::new();
        // Not `message`, which is the text of a "New message" in the templates.
        let call = match graph.nodes[id].kind.as_str() {
            "core.react" => {
                self.reaction = true;
                let template = text(graph, id, "emoji");
                let emoji = self.template(template, false);
                if is_literal(template) {
                    quote!(ctx.messages(channel).react(message_id, reaction(#emoji)))
                } else {
                    prepare = quote!(let emoji = #emoji;);
                    quote!(ctx.messages(channel).react(message_id, reaction(&emoji)))
                }
            }
            "core.pin" => quote!(ctx.messages(channel).pin(message_id, None)),
            "core.unpin" => quote!(ctx.messages(channel).unpin(message_id, None)),
            "core.edit_message" => {
                let edit = self.message(id);
                quote! {
                    ctx.messages(channel)
                        .edit(message_id, &djs_rs::model::rest::EditMessage::default() #edit)
                }
            }
            other => unreachable!("{other} is not a message action"),
        };
        quote! {
            let (channel, message_id) = #target;
            #prepare
            #call.await?;
        }
    }

    /// The channel and ID of the event's message or of the last one sent (D-103).
    pub(super) fn message_target(&self, which: &str) -> TokenStream {
        if which == "event" {
            self.event
                .expect("validated: the event's message")
                .message_ids()
        } else {
            quote!(
                last_sent
                    .get()
                    .ok_or("no message was sent before this node")?
            )
        }
    }
}

/// Who a message may notify: only the mentions its author wrote. A `{….mention}` variable
/// notifies its user or role, and `@everyone`/`@here` work only typed into the template. Text
/// from users, such as a text option or a nickname, never notifies anyone, so
/// `/ban reason:@everyone` cannot ping the server.
fn allowed_mentions(
    template: &str,
    options: &[CommandOption],
    everyone: bool,
    author: &dyn Fn() -> TokenStream,
) -> TokenStream {
    let segments = template::parse(template).expect("validated templates parse");
    let mut add = Vec::new();
    for segment in &segments {
        match segment {
            Segment::Text(_) => {}
            Segment::Var(path) if path.join(".") == "user.mention" => {
                let author = author();
                add.push(quote!(mentions.users.push(#author);));
            }
            Segment::Var(path) if path.join(".") == "created_role.mention" => {
                add.push(quote!(mentions.roles.push(created_role.id);));
            }
            Segment::Var(path) => {
                let path = path.join(".");
                if let Some((_, option, Some("mention"))) = option_path(&path, options) {
                    let name = &option.name;
                    add.push(match option.ty {
                        DataType::User => {
                            quote!(mentions.users.extend(cmd.get_user(#name).map(|user| user.id));)
                        }
                        DataType::Role => {
                            quote!(mentions.roles.extend(cmd.get_role(#name).map(|role| role.id));)
                        }
                        // Channel mentions notify no one.
                        _ => continue,
                    });
                }
            }
        }
    }
    if everyone {
        add.push(quote! {
            mentions
                .parse
                .push(djs_rs::model::message::AllowedMentionType::Everyone);
        });
    }
    if add.is_empty() {
        return quote!(djs_rs::model::message::AllowedMentions::default());
    }
    quote!({
        let mut mentions = djs_rs::model::message::AllowedMentions::default();
        #(#add)*
        mentions
    })
}

/// Whether the variable is a mention the bot builds, `<@id>`, `<@&id>` or `<#id>`, rather
/// than text that could come from users. Decided by the variable, not by its name's ending:
/// a text option may be called `mention`.
pub(super) fn is_mention(path: &str, options: &[CommandOption]) -> bool {
    match option_path(path, options) {
        Some((_, option, field)) => {
            field == Some("mention")
                && matches!(
                    option.ty,
                    DataType::User | DataType::Channel | DataType::Role
                )
        }
        None => matches!(
            path,
            "user.mention"
                | "channel.mention"
                | "created_channel.mention"
                | "created_thread.mention"
                | "created_role.mention"
        ),
    }
}

/// Whether the template's own text has `@everyone` or `@here`. Discord allows both or
/// neither, so the variables' values are then made harmless with `quiet`.
fn mentions_everyone(template: &str) -> bool {
    template::parse(template)
        .expect("validated templates parse")
        .iter()
        .any(|segment| match segment {
            Segment::Text(text) => text.contains("@everyone") || text.contains("@here"),
            Segment::Var(_) => false,
        })
}
