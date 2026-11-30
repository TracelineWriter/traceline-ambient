use crate::session::Display;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Window,
    Application,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Wait,
    CloseWindow,
    QuitApplication,
    WarnWindow,
    ConfirmQuit,
}

struct Request {
    target: Target,
    revision: Option<u64>,
    acknowledged: bool,
    warned: bool,
}

#[derive(Default)]
pub struct Gate {
    request: Option<Request>,
    terminating: bool,
}

pub fn close_ready(revision: u64, display: &Display, disconnected: bool) -> bool {
    disconnected || display.revision >= revision
}

impl Gate {
    pub fn application_pending(&self) -> bool {
        self.terminating
            || self
                .request
                .as_ref()
                .is_some_and(|request| request.target == Target::Application)
    }

    pub fn begin(&mut self, target: Target, revision: Option<u64>) {
        if self.application_pending() {
            return;
        }
        self.request = Some(Request {
            target,
            revision,
            acknowledged: revision.is_none(),
            warned: false,
        });
    }

    pub fn terminating(&self) -> bool {
        self.terminating
    }

    pub fn cancel_application(&mut self) -> bool {
        if self.terminating || !self.application_pending() {
            return false;
        }
        self.request = None;
        true
    }

    // Audio refreshes reuse ledgers; recovery comparison waits for changed notes or a save acknowledgement.
    pub fn needs_poll(&self, display: &Display, disconnected: bool, notes_changed: bool) -> bool {
        self.request.as_ref().is_some_and(|request| {
            notes_changed
                || (!request.acknowledged
                    && request
                        .revision
                        .is_some_and(|revision| close_ready(revision, display, disconnected)))
        })
    }

    pub fn poll(&mut self, display: &Display, disconnected: bool, notes_safe: bool) -> Decision {
        let Some(request) = &mut self.request else {
            return Decision::Wait;
        };
        request.acknowledged |= request
            .revision
            .is_some_and(|revision| close_ready(revision, display, disconnected));
        if !request.acknowledged {
            return Decision::Wait;
        }
        if notes_safe {
            let target = request.target;
            self.request = None;
            return match target {
                Target::Window => Decision::CloseWindow,
                Target::Application => {
                    self.terminating = true;
                    Decision::QuitApplication
                }
            };
        }
        if request.target == Target::Window {
            self.request = None;
            return Decision::WarnWindow;
        }
        if !request.warned {
            request.warned = true;
            return Decision::ConfirmQuit;
        }
        Decision::Wait
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::sync::atomic::{AtomicBool, Ordering};

    static REQUESTED: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" {
        fn traceline_quit_install(request: extern "C" fn()) -> bool;
        fn traceline_quit_reply(allow: bool);
    }

    extern "C" fn request() {
        // Native Quit returns Cancel; the normal GPUI loop owns the pending decision.
        REQUESTED.store(true, Ordering::Release);
    }

    pub fn install() -> Result<(), &'static str> {
        if unsafe { traceline_quit_install(request) } {
            Ok(())
        } else {
            Err("Could not install safe application Quit. The player has not opened any notes.")
        }
    }

    pub fn take_request() -> bool {
        REQUESTED.swap(false, Ordering::AcqRel)
    }

    pub fn reply(allow: bool) {
        // AppKit termination must run on the main thread, outside GPUI's borrow.
        unsafe { traceline_quit_reply(allow) }
    }
}

#[cfg(target_os = "macos")]
pub use native::{install, reply, take_request};

#[cfg(not(target_os = "macos"))]
pub fn install() -> Result<(), &'static str> {
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn take_request() -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub fn reply(_: bool) {}
