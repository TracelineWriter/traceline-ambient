use gpui::{prelude::*, *};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub struct Changed(pub String);

pub struct Comment {
    pub focus: FocusHandle,
    pub text: String,
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
}

impl EventEmitter<Changed> for Comment {}

impl Comment {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        let end = text.len();
        Self {
            focus: cx.focus_handle(),
            text,
            selection: end..end,
            reversed: false,
            marked: None,
            line: None,
            bounds: None,
            scroll: px(0.),
        }
    }

    fn utf8(&self, offset: usize) -> usize {
        let mut count = 0;
        for (index, ch) in self.text.char_indices() {
            if count >= offset {
                return index;
            }
            count += ch.len_utf16();
        }
        self.text.len()
    }

    fn utf16(&self, offset: usize) -> usize {
        self.text[..offset].encode_utf16().count()
    }
    fn range(&self, range: Range<usize>) -> Range<usize> {
        self.utf8(range.start)..self.utf8(range.end)
    }
    fn external(&self, range: Range<usize>) -> Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.replace(['\n', '\r'], " ");
        crate::quit::invalidate_notes();
        self.text.replace_range(range.clone(), &text);
        let end = range.start + text.len();
        self.selection = end..end;
        self.reversed = false;
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.emit(Changed(self.text.clone()));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let command = event.keystroke.modifiers.platform || event.keystroke.modifiers.control;
        let key = event.keystroke.key.as_str();
        match key {
            "a" if command => {
                self.selection = 0..self.text.len();
                self.reversed = false;
            }
            "c" | "x" if command => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    self.text[self.selection.clone()].into(),
                ));
                if key == "x" {
                    self.replace(self.selection.clone(), "", window, cx);
                }
            }
            "v" if command => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(self.selection.clone(), &text, window, cx);
                }
            }
            "backspace" | "delete" => {
                let mut range = self.selection.clone();
                if range.is_empty() {
                    if key == "backspace" {
                        range.start = self.text[..range.start]
                            .grapheme_indices(true)
                            .next_back()
                            .map_or(0, |(index, _)| index);
                    } else {
                        range.end = self
                            .text
                            .grapheme_indices(true)
                            .map(|(index, _)| index)
                            .find(|&index| index > range.end)
                            .unwrap_or(self.text.len());
                    }
                }
                self.replace(range, "", window, cx);
            }
            "left" | "right" | "home" | "end" => {
                let extend = event.keystroke.modifiers.shift;
                let cursor = if self.reversed {
                    self.selection.start
                } else {
                    self.selection.end
                };
                let anchor = if self.reversed {
                    self.selection.end
                } else {
                    self.selection.start
                };
                let offset = match key {
                    "home" => 0,
                    "end" => self.text.len(),
                    "left" if !extend && !self.selection.is_empty() => self.selection.start,
                    "right" if !extend && !self.selection.is_empty() => self.selection.end,
                    "left" => self
                        .text
                        .grapheme_indices(true)
                        .rev()
                        .find_map(|(index, _)| (index < cursor).then_some(index))
                        .unwrap_or(0),
                    _ => self
                        .text
                        .grapheme_indices(true)
                        .find_map(|(index, _)| (index > cursor).then_some(index))
                        .unwrap_or(self.text.len()),
                };
                self.selection = if extend {
                    anchor.min(offset)..anchor.max(offset)
                } else {
                    offset..offset
                };
                self.reversed = extend && offset < anchor;
            }
            _ => return,
        }
        window.notify_text_selection_changed(&self.focus);
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for Comment {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range(range);
        *actual = Some(self.external(range.clone()));
        Some(self.text[range].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.external(self.selection.clone()),
            reversed: self.reversed,
        })
    }
    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection = self.range(range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|range| self.external(range))
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|range| self.range(range))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        self.replace(range, text, window, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|range| self.range(range))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        let start = range.start;
        self.replace(range, text, window, cx);
        let end = self.selection.end;
        if end > start {
            self.marked = Some(start..end);
        }
        if let Some(selected) = selected {
            let base = self.utf16(start);
            let length = self.utf16(end) - base;
            self.selection =
                self.range(base + selected.start.min(length)..base + selected.end.min(length));
        }
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range(range);
        let line = self.line.as_ref()?;
        Some(Bounds::from_corners(
            point(
                bounds.left() + line.x_for_index(range.start) - self.scroll,
                bounds.top(),
            ),
            point(
                bounds.left() + line.x_for_index(range.end) - self.scroll,
                bounds.bottom(),
            ),
        ))
    }
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let bounds = self.bounds?;
        Some(
            self.utf16(
                self.line
                    .as_ref()?
                    .closest_index_for_x(point.x - bounds.left() + self.scroll),
            ),
        )
    }
}

impl Render for Comment {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = cx.entity();
        let paint_input = input.clone();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .w_full()
            .h(px(38.))
            .px_2()
            .py_1()
            .bg(rgb(0x101813))
            .border_1()
            .border_color(rgb(if self.focus.is_focused(window) {
                0xb7efbf
            } else {
                0x626d63
            }))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    window.focus(&view.focus, cx);
                    if let (Some(line), Some(bounds)) = (&view.line, view.bounds) {
                        let offset = line
                            .closest_index_for_x(event.position.x - bounds.left() + view.scroll);
                        view.selection = offset..offset;
                        view.reversed = false;
                    }
                    window.notify_text_selection_changed(&view.focus);
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let view = input.read(cx);
                        let style = window.text_style();
                        let text: SharedString = view.text.clone().into();
                        let run = TextRun {
                            len: text.len(),
                            font: style.font(),
                            color: style.color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = window.text_system().shape_line(
                            text,
                            style.font_size.to_pixels(window.rem_size()),
                            &[run],
                            None,
                        );
                        let cursor = line.x_for_index(if view.reversed {
                            view.selection.start
                        } else {
                            view.selection.end
                        });
                        let scroll = (cursor - bounds.size.width + px(4.)).max(px(0.));
                        (line, scroll)
                    },
                    move |bounds, (line, scroll), window, cx| {
                        let view = paint_input.read(cx);
                        let focus = view.focus.clone();
                        let selection = view.selection.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, paint_input.clone()),
                            cx,
                        );
                        let origin = point(bounds.left() - scroll, bounds.top());
                        if focus.is_focused(window) {
                            let left = origin.x + line.x_for_index(selection.start);
                            let right = origin.x + line.x_for_index(selection.end);
                            window.paint_quad(fill(
                                Bounds::from_corners(
                                    point(left, bounds.top()),
                                    point(
                                        if selection.is_empty() {
                                            left + px(1.)
                                        } else {
                                            right
                                        },
                                        bounds.bottom(),
                                    ),
                                ),
                                rgb(if selection.is_empty() {
                                    0xccf0d2
                                } else {
                                    0x465e4b
                                }),
                            ));
                        }
                        let _ = line.paint(
                            origin,
                            window.line_height(),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                        paint_input.update(cx, |view, _| {
                            view.line = Some(line);
                            view.bounds = Some(bounds);
                            view.scroll = scroll;
                        });
                    },
                )
                .w_full()
                .h_full(),
            )
    }
}
