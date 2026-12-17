//! Screen forms share a snapshot on Add. Event follow-ups never leave the editor.
use super::{Client, Draft, Reader, Template, chat::close_button};
use crate::i18n::tr;
use crate::{Mode, Projection};
use gladterm_plugin::{Composer, Control, Field, FieldValue, FormValues, Section, SectionAction};
use gpui::{App, Context, Div, Entity, FontWeight, MouseButton, Window, div, prelude::*, px, rgb};
use std::collections::BTreeMap;

enum Destination {
    Plugin {
        section: Section,
        button: usize,
    },
    Inline {
        seq: u64,
        action: SectionAction,
    },
    FollowUp {
        section: Section,
        questions: Vec<Template>,
        fields: Vec<Field>,
    },
}

impl Destination {
    fn follow_up(section: Section, presets: &[Template]) -> Self {
        let questions = if presets.is_empty() {
            [
                ("Explain", "What does this activity mean?"),
                (
                    "Check risks",
                    "What risks or unexpected effects should I check?",
                ),
                ("Next steps", "What should I check next, and why?"),
            ]
            .into_iter()
            .map(|(label, text)| Template {
                label: tr(label).into(),
                text: tr(text).into(),
            })
            .collect()
        } else {
            presets.to_vec()
        };
        let fields = vec![
            Field {
                id: "question".into(),
                label: tr("Question").into(),
                control: Control::Choice {
                    options: questions.iter().map(|q| q.label.clone()).collect(),
                },
            },
            Field {
                id: "details".into(),
                label: tr("Quote details").into(),
                control: Control::Toggle { checked: true },
            },
            Field {
                id: "notes".into(),
                label: tr("Additional context").into(),
                control: Control::Text {
                    placeholder: tr("Optional details or constraints").into(),
                },
            },
        ];
        Self::FollowUp {
            section,
            questions,
            fields,
        }
    }

    fn fields(&self) -> &[Field] {
        match self {
            Self::Plugin { section, button } => &section.actions[*button].fields,
            Self::Inline { action, .. } => &action.fields,
            Self::FollowUp { fields, .. } => fields,
        }
    }
}

fn selected_question<'a>(questions: &'a [Template], values: &FormValues) -> &'a str {
    let FieldValue::Text(label) = &values["question"] else {
        unreachable!()
    };
    &questions.iter().find(|q| q.label == *label).unwrap().text
}

fn follow_up_text(questions: &[Template], title: &str, body: &str, values: &FormValues) -> String {
    // Both the controls and their values are local. Never interpret placeholders
    // or markup from a log line, even when it resembles a template.
    let FieldValue::Text(notes) = &values["notes"] else {
        unreachable!()
    };
    let mut text = format!("> {title}\n");
    if values["details"] == FieldValue::Checked(true) {
        for line in body.split('\n') {
            text.push_str("> ");
            text.push_str(line);
            text.push('\n');
        }
    }
    text.push_str(selected_question(questions, values));
    if !notes.is_empty() {
        text.push('\n');
        text.push_str(notes);
    }
    text
}

pub(super) struct Form {
    destination: Destination,
    body: String,
    choices: FormValues,
    editors: BTreeMap<String, Entity<Draft>>,
}

impl Form {
    fn new(body: String, destination: Destination, cx: &mut App) -> Self {
        let mut choices = FormValues::new();
        let mut editors = BTreeMap::new();
        for field in destination.fields() {
            let value = match &field.control {
                Control::Choice { options } => FieldValue::Text(options[0].clone()),
                Control::Toggle { checked } => FieldValue::Checked(*checked),
                Control::Text { placeholder } => {
                    let editor = cx.new(|cx| {
                        let mut editor = Draft::new(cx);
                        editor.composer = Some(Composer {
                            label: field.label.clone(),
                            placeholder: placeholder.clone(),
                            rows: 2,
                            monospace: false,
                            side: false,
                        });
                        editor
                    });
                    editors.insert(field.id.clone(), editor);
                    continue;
                }
            };
            choices.insert(field.id.clone(), value);
        }
        Self {
            destination,
            body,
            choices,
            editors,
        }
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.editors.values().any(|e| e.read(cx).composing())
    }

    fn values(&self, cx: &App) -> Result<FormValues, &'static str> {
        let mut values = self.choices.clone();
        let mut bytes = 0;
        for (id, editor) in &self.editors {
            let text = editor.read(cx).text();
            bytes += text.len();
            if bytes > 8192 || text.contains('\0') {
                return Err("Keep form notes within 8 KiB and remove NUL characters.");
            }
            values.insert(id.clone(), FieldValue::Text(text.into()));
        }
        Ok(values)
    }

    // Ignore unrelated output and movement of the card. Do not mix options
    // written for an earlier revision with new text or a new callback.
    fn matches(&self, reader: &Reader, seq: u64) -> bool {
        let original = match &self.destination {
            Destination::Plugin { section, .. } | Destination::FollowUp { section, .. } => section,
            // Inline occurrences have no stable identity across frames.
            Destination::Inline { seq: opened, .. } => return *opened == seq,
        };
        reader.layout.sections.iter().any(|s| {
            s.id == original.id
                && super::layout::same_view(s, original)
                && reader.blocks[s.start..s.start + s.count]
                    .iter()
                    .map(|b| b.text.as_str())
                    .eq(self.body.split('\n'))
        })
    }

    pub(super) fn panel(&self, side: bool, height: gpui::Pixels, cx: &Context<Client>) -> Div {
        let (badge, label, title, notice) = match &self.destination {
            Destination::Plugin { section, button } => (
                "PLUGIN FORM",
                section.actions[*button].button.label.as_str(),
                section.title.as_str(),
                "Shares this card and fields with the plugin",
            ),
            Destination::Inline { action, .. } => (
                "INLINE FORM",
                action.button.label.as_str(),
                self.body.as_str(),
                "Shares this match and fields with the plugin",
            ),
            Destination::FollowUp { section, .. } => (
                "LOCAL DRAFT",
                tr("Follow up"),
                section.title.as_str(),
                "Only edits your draft. Nothing is sent.",
            ),
        };
        let mut rows = div()
            .id("form-fields")
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px_5()
            .py_2();
        for (i, field) in self.destination.fields().iter().enumerate() {
            let caption = match &self.destination {
                Destination::FollowUp { questions, .. } if field.id == "question" => {
                    selected_question(questions, &self.choices).to_owned()
                }
                _ => field.label.clone(),
            };
            let mut row = div()
                .id(("field", i))
                .flex()
                .flex_col()
                .flex_none()
                .gap_1()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xb9cbe1))
                        .child(caption),
                );
            let mut options = div().flex().flex_wrap().gap_2();
            let option = |index: usize, label: String, active: bool, value: FieldValue| {
                let key = field.id.clone();
                div()
                    .id(("option", index))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(0x344962))
                    .bg(rgb(0x1c2a3c))
                    .text_color(rgb(0xb9d8fa))
                    .hover(|s| s.bg(rgb(0x294059)))
                    .when(active, |s| {
                        s.bg(rgb(0x123f5c))
                            .border_color(rgb(crate::SKY))
                            .text_color(rgb(0xbae6fd))
                    })
                    .when(
                        active && matches!(field.control, Control::Toggle { .. }),
                        |s| {
                            s.flex()
                                .items_center()
                                .gap_1()
                                .child(crate::icon!("check", 14.))
                        },
                    )
                    .child(label)
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |client, _, _, cx| {
                        if let Some(form) = &mut client.reader.form {
                            form.choices.insert(key.clone(), value.clone());
                            cx.notify();
                        }
                    }))
            };
            match &field.control {
                Control::Choice { options: labels } => {
                    for (n, label) in labels.iter().enumerate() {
                        let value = FieldValue::Text(label.clone());
                        options = options.child(option(
                            n,
                            label.clone(),
                            self.choices[&field.id] == value,
                            value,
                        ));
                    }
                    row = row.child(options);
                }
                Control::Toggle { .. } => {
                    let checked = self.choices[&field.id] == FieldValue::Checked(true);
                    row = row.flex_row().items_center().gap_3().child(option(
                        0,
                        tr(if checked { "Yes" } else { "No" }).into(),
                        checked,
                        FieldValue::Checked(!checked),
                    ));
                }
                Control::Text { .. } => row = row.child(self.editors[&field.id].clone()),
            }
            rows = rows.child(row);
        }
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_md()
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(tr(label))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_5()
            .pt_2()
            .pb_1()
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xd0bfff))
                    .rounded_sm()
                    .px_2()
                    .bg(rgb(0x3a3055))
                    .child(tr(badge)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{label}    ·    {title}")),
            )
            .child(
                close_button()
                    .on_click(cx.listener(|client, _, window, cx| client.cancel_form(window, cx))),
            );
        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_5()
            .py_3()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(0x9eb3ce))
                    .child(tr(notice)),
            )
            .child(
                button("cancel-form", "Cancel")
                    .bg(rgb(0x26374a))
                    .hover(|s| s.bg(rgb(0x355372)))
                    .on_click(cx.listener(|client, _, window, cx| client.cancel_form(window, cx))),
            )
            .child(
                button("apply-form", "Add to draft")
                    .bg(rgb(crate::SKY))
                    .text_color(rgb(0x10151e))
                    .hover(|s| s.bg(rgb(0xa6f4de)))
                    .on_click(cx.listener(|client, _, window, cx| client.submit_form(window, cx))),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .bg(rgb(0x151f2c))
            .text_size(px(13.))
            .border_color(rgb(0x273546))
            .when(side, |s| s.w(px(460.)).h_full().border_l_1())
            .when(!side, |s| {
                s.w_full().h(px(320.).min(height * 0.56)).border_t_1()
            })
            .child(header)
            .child(rows)
            .child(footer)
    }
}

impl Reader {
    pub(crate) fn focus_input(&self, window: &mut Window, cx: &mut App) {
        let target = if let Some(form) = &self.form {
            form.destination
                .fields()
                .iter()
                .find_map(|f| form.editors.get(&f.id))
                .map_or(&self.focus, |e| &e.read(cx).focus)
        } else if self.visible() {
            &self.editor.read(cx).focus
        } else {
            &self.focus
        };
        window.focus(&target.clone(), cx);
    }

    /// The message or a text field of the form has the keyboard.
    pub(crate) fn text_focused(&self, window: &Window, cx: &App) -> bool {
        let fields = self.form.iter().flat_map(|form| form.editors.values());
        std::iter::once(&self.editor)
            .chain(fields)
            .any(|editor| editor.read(cx).focus.is_focused(window))
    }

    pub(crate) fn form_open(&self) -> bool {
        self.form.is_some()
    }

    pub(crate) fn matches_form(&self, fields: &FormValues, cx: &App) -> bool {
        match &self.form {
            None => fields.is_empty(),
            Some(form) => form.values(cx).as_ref() == Ok(fields),
        }
    }
}

impl Client {
    pub(super) fn section_action(
        &mut self,
        index: usize,
        button: usize,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handoff.is_some() || self.reader.form_open() {
            return;
        }
        let destination = if let Mode::Reader(Projection::Events { input, .. }) = &self.mode {
            if let Err(message) = self.reader.editable_text(cx) {
                return self.status(message, cx);
            }
            Destination::follow_up(
                self.reader.layout.sections[index].clone(),
                input.as_ref().map_or(&[], |input| &input.follow_up),
            )
        } else {
            if let Err(message) = self.editor(cx) {
                return self.status(message, cx);
            }
            let action = &self.reader.layout.sections[index].actions[button];
            if action.fields.is_empty() {
                return self.send_action(
                    action.button.id.clone(),
                    body,
                    FormValues::new(),
                    window,
                    cx,
                );
            }
            Destination::Plugin {
                section: self.reader.layout.sections[index].clone(),
                button,
            }
        };
        self.open_form(body, destination, window, cx);
    }

    pub(super) fn inline_action(
        &mut self,
        action: SectionAction,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handoff.is_some() || self.reader.form_open() {
            return;
        }
        if action.fields.is_empty() {
            return self.send_action(action.button.id, body, FormValues::new(), window, cx);
        }
        let seq = match self.editor(cx) {
            Ok((_, seq, _)) => seq,
            Err(e) => return self.status(e, cx),
        };
        self.open_form(body, Destination::Inline { seq, action }, window, cx);
    }

    fn open_form(
        &mut self,
        body: String,
        destination: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = Form::new(body, destination, cx);
        self.reader.form = Some(Box::new(form));
        self.reader.focus_input(window, cx);
        self.status(
            "Esc cancels. Closing or switching views discards these fields.",
            cx,
        );
    }

    pub(crate) fn cancel_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        self.reader.form = None;
        window.focus(&self.reader.editor.read(cx).focus.clone(), cx);
        self.status("Form closed. Your draft is unchanged.", cx);
    }

    fn submit_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.reader.form else {
            return;
        };
        if !form.matches(&self.reader, self.frame.seq) {
            return self.status(
                "Source changed. Copy your notes, cancel and reopen the form.",
                cx,
            );
        }
        let fields = match form.values(cx) {
            Ok(values) => values,
            Err(e) => return self.status(e, cx),
        };
        let id = match &form.destination {
            Destination::Plugin { section, button } => section.actions[*button].button.id.clone(),
            Destination::Inline { action, .. } => action.button.id.clone(),
            Destination::FollowUp {
                section, questions, ..
            } => {
                if self.handoff.is_some() {
                    return self.status("Finish switching views before adding a question.", cx);
                }
                if let Err(message) = self.reader.editable_text(cx) {
                    return self.status(message, cx);
                }
                let text = follow_up_text(questions, &section.title, &form.body, &fields);
                self.reader.add_to_draft(&text, window, cx);
                return self.status("Added to the local draft. Review before sharing.", cx);
            }
        };
        self.send_action(id, form.body.clone(), fields, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_up_quotes_each_source_line_and_keeps_user_text_literal() {
        let questions = [Template {
            label: "解释".into(),
            text: "如何解释？".into(),
        }];
        let mut values = FormValues::from([
            ("question".into(), FieldValue::Text("解释".into())),
            ("details".into(), FieldValue::Checked(true)),
            (
                "notes".into(),
                FieldValue::Text("补充\n${selection}".into()),
            ),
        ]);
        assert_eq!(
            follow_up_text(&questions, "编译", "**build**\n\n${notes}", &values),
            "> 编译\n> **build**\n> \n> ${notes}\n如何解释？\n补充\n${selection}"
        );
        values.insert("details".into(), FieldValue::Checked(false));
        values.insert("notes".into(), FieldValue::Text(String::new()));
        assert_eq!(
            follow_up_text(&questions, "编译", "private", &values),
            "> 编译\n如何解释？"
        );
    }
}
