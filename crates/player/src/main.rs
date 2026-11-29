mod comment;
#[cfg(test)]
mod marker_tests;
mod markers;
mod session;
mod worker;

use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, PathPromptOptions, SharedString,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use session::{Display, State, elapsed};
use std::time::Duration;
use worker::{Command, Worker};

struct PlayerWindow {
    worker: Option<Worker>,
    display: Display,
    focus: FocusHandle,
    control: usize,
    opening: bool,
    picker_error: Option<String>,
    font: SharedString,
    editing: Option<(std::path::PathBuf, u64, gpui::Entity<comment::Comment>)>,
    edit_subscription: Option<gpui::Subscription>,
    next_marker: u64,
    pending_revision: u64,
    marker_scroll: gpui::ScrollHandle,
}

impl PlayerWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let (mut worker, error) = match Worker::start() {
            Ok(worker) => (Some(worker), None),
            Err(error) => (
                None,
                Some(format!(
                    "Could not start playback: {error}. Close and reopen the player."
                )),
            ),
        };
        if let Some(worker) = &mut worker {
            worker.finish_on_quit(cx);
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this
                    .update(cx, |view, cx| {
                        if let Some(worker) = &view.worker {
                            while let Ok(display) = worker.updates.try_recv() {
                                let previous_path = view.display.path.clone();
                                let focused_marker =
                                    view.control.checked_sub(5).and_then(|index| {
                                        view.display
                                            .ledger
                                            .markers
                                            .get(index / 3)
                                            .map(|marker| (marker.id, index % 3))
                                    });
                                if !view
                                    .display
                                    .refresh_if_current(display, view.pending_revision)
                                {
                                    continue;
                                }
                                if previous_path != view.display.path {
                                    view.editing = None;
                                    view.edit_subscription = None;
                                    view.control = view.control.min(4);
                                } else if let Some((id, action)) = focused_marker
                                    && let Some(row) = view
                                        .display
                                        .ledger
                                        .markers
                                        .iter()
                                        .position(|marker| marker.id == id)
                                {
                                    view.control = 5 + row * 3 + action;
                                }
                                view.next_marker = view.next_marker.max(
                                    view.display
                                        .ledger
                                        .markers
                                        .iter()
                                        .map(|marker| marker.id)
                                        .max()
                                        .unwrap_or(0)
                                        .saturating_add(1),
                                );
                                cx.notify();
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let fonts = cx.text_system().all_font_names();
        let font = ["DejaVu Sans Mono", "Menlo", "Consolas", "Liberation Mono"]
            .into_iter()
            .find(|name| fonts.iter().any(|font| font == name))
            .unwrap_or("monospace")
            .into();
        Self {
            worker,
            display: Display {
                error,
                ..Display::default()
            },
            focus,
            control: 0,
            opening: false,
            picker_error: None,
            font,
            editing: None,
            edit_subscription: None,
            next_marker: 1,
            pending_revision: 0,
            marker_scroll: gpui::ScrollHandle::new(),
        }
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        if let Some(worker) = &self.worker {
            match worker.send(command) {
                Ok(revision) => self.pending_revision = revision,
                Err(error) => self.display.error = Some(error),
            }
        }
        cx.notify();
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if self.opening {
            return;
        }
        self.opening = true;
        self.picker_error = None;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a Traceline Ambient score".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = paths.await;
            let _ = this.update(cx, |view, cx| {
                view.opening = false;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() { view.send(Command::Open(path), cx); }
                    }
                    Ok(Ok(None)) => {}
                    _ => view.picker_error = Some("Could not open the file picker. Check your desktop file-picker service and try again.".into()),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn can_play(&self) -> bool {
        self.worker.is_some()
            && matches!(
                self.display.state,
                State::Ready | State::Stopped | State::Paused
            )
    }

    fn can_stop(&self) -> bool {
        matches!(self.display.state, State::Playing | State::Paused)
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.control = index;
        match index {
            0 => self.open(cx),
            1 if self.can_play() => {
                self.display.state = State::Starting;
                self.send(Command::Play, cx);
            }
            2 if self.can_stop() => {
                self.display.state = State::Stopping;
                self.send(Command::Stop, cx);
            }
            3 => self.mark(false, window, cx),
            index if index >= 5 => {
                let row = (index - 5) / 3;
                if index == 5 + self.display.ledger.markers.len() * 3
                    && self.display.ledger.error.is_some()
                {
                    self.send(Command::RetrySave, cx);
                } else if let Some(marker) = self.display.ledger.markers.get(row).cloned() {
                    match (index - 5) % 3 {
                        0 => self.edit(marker.id, marker.note, window, cx),
                        1 => {
                            if let Some(path) = &self.display.path {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    marker.copied(path),
                                ));
                            }
                        }
                        _ if !matches!(
                            self.display.state,
                            State::Starting | State::Preparing | State::Stopping
                        ) =>
                        {
                            if let Some(path) = self.display.path.clone() {
                                self.display.state = State::Preparing;
                                self.send(
                                    Command::Replay {
                                        path,
                                        id: marker.id,
                                    },
                                    cx,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn edit(&mut self, id: u64, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.display.path.clone() else {
            return;
        };
        let editor = cx.new(|cx| comment::Comment::new(text, cx));
        let save_path = path.clone();
        self.edit_subscription = Some(cx.subscribe(
            &editor,
            move |view, _, change: &comment::Changed, cx| {
                view.send(
                    Command::Note {
                        path: save_path.clone(),
                        id,
                        text: change.0.clone(),
                    },
                    cx,
                );
            },
        ));
        let focus = editor.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.editing = Some((path, id, editor));
        cx.notify();
    }

    fn mark(&mut self, pause: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.display.state != State::Playing {
            return;
        }
        let (Some(reader), Some(path)) = (&self.display.position, &self.display.path) else {
            return;
        };
        let position = reader.read();
        let Some(context) = &self.display.context else {
            return;
        };
        let rate = reader.sample_rate;
        let id = self.next_marker;
        self.next_marker = self.next_marker.saturating_add(1);
        let marker = markers::Marker::capture(id, position, rate, self.display.volume, context);
        self.send(
            Command::Mark {
                path: path.clone(),
                marker,
                pause,
            },
            cx,
        );
        if pause {
            self.edit(id, String::new(), window, cx);
        }
    }

    fn volume(&mut self, volume: u8, cx: &mut Context<Self>) {
        self.control = 4;
        self.display.volume = volume.min(100);
        self.send(Command::Volume(self.display.volume), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, _, editor)) = &self.editing
            && editor.read(cx).focus.is_focused(window)
        {
            if matches!(event.keystroke.key.as_str(), "escape" | "enter" | "tab") {
                self.editing = None;
                self.edit_subscription = None;
                window.focus(&self.focus, cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        let controls = 5
            + self.display.ledger.markers.len() * 3
            + usize::from(self.display.ledger.error.is_some());
        match event.keystroke.key.as_str() {
            "m" | "M"
                if !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.is_held =>
            {
                self.mark(event.keystroke.modifiers.shift, window, cx);
            }
            "tab" => {
                self.control = (self.control
                    + if event.keystroke.modifiers.shift {
                        controls - 1
                    } else {
                        1
                    })
                    % controls
            }
            "o" if event.keystroke.modifiers.control || event.keystroke.modifiers.platform => {
                self.open(cx)
            }
            "enter" | "space" => self.activate(self.control, window, cx),
            "left" | "down" if self.control == 4 => {
                self.volume(self.display.volume.saturating_sub(5), cx)
            }
            "right" | "up" if self.control == 4 => {
                self.volume(self.display.volume.saturating_add(5).min(100), cx)
            }
            "home" if self.control == 4 => self.volume(0, cx),
            "end" if self.control == 4 => self.volume(100, cx),
            _ => return,
        }
        if self.control >= 5 {
            self.marker_scroll
                .scroll_to_item(1 + (self.control - 5) / 3);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn button(
        &self,
        label: &'static str,
        index: usize,
        enabled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(SharedString::from(label))
            .px_4()
            .py_2()
            .min_w(px(86.))
            .text_center()
            .bg(rgb(if enabled { 0x3b443c } else { 0x303731 }))
            .border_1()
            .border_color(rgb(
                if self.control == index && self.focus.is_focused(window) {
                    0xb7efbf
                } else {
                    0x626d63
                },
            ))
            .text_color(rgb(if enabled { 0xf0f4ef } else { 0x909a92 }))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x4b574d)))
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                if index == 3 {
                    view.mark(false, window, cx);
                } else {
                    window.focus(&view.focus, cx);
                    view.activate(index, window, cx);
                }
            }))
            .child(label)
    }
}

impl Render for PlayerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("player")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .p_5()
            .gap_3()
            .bg(rgb(0x292e2a))
            .text_color(rgb(0xf0f4ef))
            .font_family(self.font.clone())
            .text_size(px(15.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Traceline Ambient"),
                    )
                    .child(self.button(
                        if self.opening {
                            "Opening…"
                        } else {
                            "Open…"
                        },
                        0,
                        !self.opening,
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .flex_1()
                    .min_h(px(152.))
                    .bg(rgb(0x101813))
                    .border_1()
                    .border_color(rgb(0x535f54))
                    .text_color(rgb(0xccf0d2))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_ellipsis()
                                    .child(self.display.title.clone()),
                            )
                            .child(div().flex_shrink_0().child(self.display.state.label())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_end()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .child(
                                        div()
                                            .text_size(px(40.))
                                            .child(elapsed(self.display.seconds)),
                                    )
                                    .child(div().text_size(px(12.)).child("Elapsed")),
                            )
                            .child(div().child(format!(
                                "Section: {}",
                                self.display.section.as_deref().unwrap_or("—")
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.button("Play", 1, self.can_play(), window, cx))
                    .child(self.button("Stop", 2, self.can_stop(), window, cx))
                    .child(self.button("Mark · M", 3, self.display.state == State::Playing, window, cx))
                    .child(div().flex_1())
                    .child(div().child("Volume"))
                    .child(
                        div()
                            .id("volume")
                            .flex()
                            .h(px(30.))
                            .items_center()
                            .border_1()
                            .border_color(rgb(if self.control == 4 && self.focus.is_focused(window) {
                                0xb7efbf
                            } else {
                                0x626d63
                            }))
                            .children((0..=20u8).map(|step| {
                                let volume = step * 5;
                                div()
                                    .id(("level", u64::from(step)))
                                    .w(px(6.))
                                    .h(px(22.))
                                    .cursor_pointer()
                                    .bg(rgb(if volume <= self.display.volume {
                                        0xa8dcaf
                                    } else {
                                        0x3b443c
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |view, _, window, cx| {
                                            window.focus(&view.focus, cx);
                                            view.volume(volume, cx);
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |view, event: &gpui::MouseMoveEvent, _, cx| {
                                            if event.dragging() {
                                                view.volume(volume, cx);
                                            }
                                        },
                                    ))
                            })),
                    )
                    .child(
                        div()
                            .w(px(40.))
                            .text_right()
                            .child(format!("{}%", self.display.volume)),
                    ),
            )
            .child(
                div().id("markers").track_scroll(&self.marker_scroll).flex().flex_col().gap_2().h(px(160.)).flex_shrink_0().overflow_y_scroll()
                    .child(format!("Markers ({}) · Shift-M: mark, pause and comment", self.display.ledger.markers.len()))
                    .children(self.display.ledger.markers.iter().enumerate().map(|(row, marker)| {
                        let changed = self.display.context.as_ref().map(|context| &context.identity) != Some(&marker.identity);
                        div().id(("marker", marker.id)).flex().flex_col().gap_1().p_2().bg(rgb(0x101813))
                            .child(div().flex().items_center().gap_2()
                                .child(div().flex_1().min_w_0().text_ellipsis().child(marker.label()))
                                .child(self.button("Note", 5 + row * 3, true, window, cx))
                                .child(self.button("Copy", 6 + row * 3, true, window, cx))
                                .child(self.button("Replay", 7 + row * 3, !matches!(self.display.state, State::Starting | State::Preparing | State::Stopping), window, cx)))
                            .when(!marker.note.is_empty(), |row| row.child(div().text_size(px(13.)).child(marker.note.clone())))
                            .when(changed, |row| row.child(div().text_size(px(12.)).text_color(rgb(0xf0d0ac)).child("Different engine, score or album version; the original time is unchanged.")))
                    }))

            )
            .when_some(self.editing.as_ref().map(|(_, _, editor)| editor.clone()), |panel, editor| panel.child(
                div().flex().flex_col().gap_1().child("Comment · Enter, Tab or Escape: finish (saved as you type)").child(editor)
            ))
            .child(
                div()
                    .id("message")
                    .flex().gap_2().items_start()
                    .h(px(56.))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .text_size(px(12.))
                    .text_color(rgb(0xf0d0ac))
                    .child(div().flex_1().min_w_0().child(
                        self.picker_error
                            .clone()
                            .or_else(|| self.display.ledger.error.clone())
                            .or_else(|| self.display.error.clone())
                            .unwrap_or_else(|| {
                                "Tab: focus · Enter: activate · Volume: ← → · Ctrl/Cmd+O: open"
                                    .into()
                            }),
                    ))
                    .when(self.display.ledger.error.is_some(), |panel| panel.child(self.button("Retry save", 5 + self.display.ledger.markers.len() * 3, true, window, cx))),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(820.), px(660.)), cx);
        if let Err(error) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.), px(620.))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Traceline Ambient".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| PlayerWindow::new(window, cx)),
        ) {
            eprintln!("Could not open the player window: {error}");
            cx.quit();
        }
        cx.activate(true);
    });
}
