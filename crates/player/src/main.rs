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
                                view.display.refresh_playback(display);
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
        }
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        if let Some(worker) = &self.worker
            && let Err(error) = worker.send(command)
        {
            self.display.error = Some(error);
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
        self.worker.is_some() && matches!(self.display.state, State::Ready | State::Stopped)
    }

    fn can_stop(&self) -> bool {
        self.display.state == State::Playing
    }

    fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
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
            _ => {}
        }
        cx.notify();
    }

    fn volume(&mut self, volume: u8, cx: &mut Context<Self>) {
        self.control = 3;
        self.display.volume = volume.min(100);
        self.send(Command::Volume(self.display.volume), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "tab" => {
                self.control = (self.control
                    + if event.keystroke.modifiers.shift {
                        3
                    } else {
                        1
                    })
                    % 4
            }
            "o" if event.keystroke.modifiers.control || event.keystroke.modifiers.platform => {
                self.open(cx)
            }
            "enter" | "space" => self.activate(self.control, cx),
            "left" | "down" if self.control == 3 => {
                self.volume(self.display.volume.saturating_sub(5), cx)
            }
            "right" | "up" if self.control == 3 => {
                self.volume(self.display.volume.saturating_add(5).min(100), cx)
            }
            "home" if self.control == 3 => self.volume(0, cx),
            "end" if self.control == 3 => self.volume(100, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn button(
        &self,
        label: &'static str,
        index: usize,
        enabled: bool,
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
            .border_color(rgb(if self.control == index {
                0xb7efbf
            } else {
                0x626d63
            }))
            .text_color(rgb(if enabled { 0xf0f4ef } else { 0x909a92 }))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x4b574d)))
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                window.focus(&view.focus, cx);
                view.activate(index, cx);
            }))
            .child(label)
    }
}

impl Render for PlayerWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                    .min_h(px(132.))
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
                    .child(self.button("Play", 1, self.can_play(), cx))
                    .child(self.button("Stop", 2, self.can_stop(), cx))
                    .child(div().flex_1())
                    .child(div().child("Volume"))
                    .child(
                        div()
                            .id("volume")
                            .flex()
                            .h(px(30.))
                            .items_center()
                            .border_1()
                            .border_color(rgb(if self.control == 3 {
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
                div()
                    .id("message")
                    .h(px(56.))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .text_size(px(12.))
                    .text_color(rgb(0xf0d0ac))
                    .child(
                        self.picker_error
                            .clone()
                            .or_else(|| self.display.error.clone())
                            .unwrap_or_else(|| {
                                "Tab: focus · Enter: activate · Volume: ← → · Ctrl/Cmd+O: open"
                                    .into()
                            }),
                    ),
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
        let bounds = Bounds::centered(None, size(px(700.), px(380.)), cx);
        if let Err(error) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(620.), px(360.))),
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
