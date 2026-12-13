//! Host-owned options for one section action. Inputs exist only while this
//! form is open. The plugin receives a snapshot on Add, never a keystroke.
use super::{Client, Draft, Reader};
use gladterm_plugin::{Composer, Control, FieldValue, FormValues, Section};
use gpui::{App, Context, Div, Entity, FontWeight, MouseButton, Window, div, prelude::*, px, rgb};
use std::collections::BTreeMap;

pub(super) struct Form {
    section: Section,
    body: String,
    choices: FormValues,
    editors: BTreeMap<String, Entity<Draft>>,
}

impl Form {
    fn new(section: &Section, body: String, cx: &mut App) -> Self {
        let mut choices = FormValues::new();
        let mut editors = BTreeMap::new();
        for field in &section.action.as_ref().unwrap().fields {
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
            section: section.clone(),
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
    fn matches(&self, reader: &Reader) -> bool {
        reader.layout.sections.iter().any(|s| {
            s.id == self.section.id
                && super::layout::same_view(s, &self.section)
                && reader.blocks[s.start..s.start + s.count]
                    .iter()
                    .map(|b| b.text.as_str())
                    .eq(self.body.split('\n'))
        })
    }

    pub(super) fn panel(&self, side: bool, window: &Window, cx: &Context<Client>) -> Div {
        let action = self.section.action.as_ref().unwrap();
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
        for (i, field) in action.fields.iter().enumerate() {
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
                        .child(field.label.clone()),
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
                        s.bg(rgb(0x1b403e))
                            .border_color(rgb(0x65cdb7))
                            .text_color(rgb(0x97f2dc))
                    })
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
                        if checked { "✓  Yes" } else { "No" }.into(),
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
                .child(label)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_5()
            .pt_3()
            .pb_1()
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xd0bfff))
                    .rounded_sm()
                    .px_2()
                    .bg(rgb(0x3a3055))
                    .child("PLUGIN FORM"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!(
                        "{}    ·    {}",
                        action.button.label, self.section.title
                    )),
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
                    .child("Shares this card and fields with the plugin"),
            )
            .child(
                button("cancel-form", "Cancel")
                    .bg(rgb(0x26374a))
                    .hover(|s| s.bg(rgb(0x355372)))
                    .on_click(cx.listener(|client, _, window, cx| client.cancel_form(window, cx))),
            )
            .child(
                button("apply-form", "Add to draft")
                    .bg(rgb(0x84e6ce))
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
                s.w_full()
                    .h(px(320.).min(window.viewport_size().height * 0.56))
                    .border_t_1()
            })
            .child(header)
            .child(rows)
            .child(footer)
    }
}

impl Reader {
    pub(crate) fn form_open(&self) -> bool {
        self.form.is_some()
    }

    pub(crate) fn matches_form(&self, fields: &FormValues, cx: &App) -> bool {
        match &self.form {
            None => fields.is_empty(),
            Some(form) => form.values(cx).as_ref() == Ok(fields),
        }
    }

    pub(crate) fn close_form(&mut self, window: &mut Window, cx: &mut App) {
        if self.form.take().is_some() {
            window.focus(&self.editor.read(cx).focus.clone(), cx);
        }
    }
}

impl Client {
    pub(super) fn section_action(
        &mut self,
        index: usize,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handoff.is_some() || self.reader.form_open() {
            return;
        }
        if let Err(message) = self.editor(cx) {
            return self.status(message, cx);
        }
        let section = &self.reader.layout.sections[index];
        let action = section.action.as_ref().unwrap();
        if action.fields.is_empty() {
            return self.send_section(
                action.button.id.clone(),
                body,
                FormValues::new(),
                window,
                cx,
            );
        }
        let form = Form::new(section, body, cx);
        let focus = action
            .fields
            .iter()
            .find_map(|f| form.editors.get(&f.id))
            .map_or(&self.reader.focus, |e| &e.read(cx).focus)
            .clone();
        window.focus(&focus, cx);
        self.reader.form = Some(Box::new(form));
        self.status(
            "Esc cancels. Closing or switching views discards these fields.",
            cx,
        );
    }

    pub(crate) fn cancel_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        self.reader.close_form(window, cx);
        self.status("Form closed. Your draft is unchanged.", cx);
    }

    fn submit_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.reader.form else {
            return;
        };
        if !form.matches(&self.reader) {
            return self.status(
                "Card changed. Copy your notes, cancel and reopen the form.",
                cx,
            );
        }
        let fields = match form.values(cx) {
            Ok(values) => values,
            Err(e) => return self.status(e, cx),
        };
        self.send_section(
            form.section.action.as_ref().unwrap().button.id.clone(),
            form.body.clone(),
            fields,
            window,
            cx,
        );
    }
}
