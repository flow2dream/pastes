//! One history selection can trigger at most one paste, into its original app.
use super::*;
use objc2_core_graphics::CGPreflightPostEventAccess;
use std::time::Instant;

// Keep the running application alive as an identity token across activation.
// Isolated checks only ever talk to a local editor and a unique pasteboard.
enum Destination {
    Application(R<NSRunningApplication>),
    Isolated(R<NSTextView>),
}

impl App {
    pub(super) fn start_paste(&mut self, intent: PasteIntent, generation: isize) {
        let pid = intent.pid;
        let own = std::process::id() as i32;
        let destination = if self.prefs.isolated {
            let Some(input) = self.test_input.clone() else {
                return;
            };
            Destination::Isolated(input)
        } else {
            if !CGPreflightPostEventAccess() {
                self.trace
                    .event("paste_permission_denied", Some(pid), Some(generation));
                self.history.needs_paste_access = true;
                self.note(self.prefs.l("已复制，尚未授权", "Copied. Access required."));
                return;
            }
            let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                .filter(|app| pid > 0 && pid != own && !app.isTerminated())
            else {
                self.note(self.prefs.l(
                    "原应用已退出，请重新选择输入框",
                    "The destination closed. Focus another input.",
                ));
                return;
            };
            let front = ui::front();
            if front != 0 && front != pid && front != own {
                self.trace
                    .event("paste_cancelled", Some(pid), Some(generation));
                return;
            }
            Destination::Application(app)
        };
        self.history.needs_paste_access = false;
        self.notice.clear();
        self.history.release_for_paste();
        if self.history.pinned {
            self.refresh();
        }
        if let Destination::Application(app) = &destination
            && ui::front() == own
        {
            // Only request an activation when Pastes itself was active (e.g.
            // after Settings). The return value is not proof of keyboard focus.
            NSApplication::sharedApplication(mt()).yieldActivationToApplication(app);
            app.activateFromApplication_options(
                &NSRunningApplication::currentApplication(),
                NSApplicationActivationOptions::empty(),
            );
        }
        let pending = PendingPaste {
            intent,
            generation,
            started: Instant::now(),
        };
        self.after(25, move |a| a.poll_paste(pending, destination));
    }

    fn poll_paste(&mut self, pending: PendingPaste, destination: Destination) {
        let pid = pending.intent.pid;
        let generation = pending.generation;
        let (front, free) = match &destination {
            Destination::Isolated(_) => (pid, true),
            Destination::Application(app) => {
                if app.isTerminated() {
                    self.trace
                        .event("paste_target_closed", Some(pid), Some(generation));
                    return;
                }
                (
                    ui::front(),
                    app.isActive()
                        && !self.history.win.panel.isKeyWindow()
                        && hotkeys::mods(NSEvent::modifierFlags_class()) == 0,
                )
            }
        };
        let step = self.focus.poll(
            pending,
            front,
            std::process::id() as i32,
            self.board.raw.changeCount(),
            free,
            Instant::now(),
        );
        let event = match step {
            PasteStep::Wait => {
                self.after(15, move |a| a.poll_paste(pending, destination));
                return;
            }
            PasteStep::Cancel => "paste_cancelled",
            PasteStep::TimedOut => {
                self.paste_problem(self.prefs.l(
                    "焦点未恢复，请点回输入框后再选一次",
                    "Refocus the destination and choose the item again.",
                ));
                "paste_timeout"
            }
            PasteStep::Deliver => {
                match destination {
                    Destination::Isolated(input) => {
                        assert!(self.prefs.isolated);
                        diagnostics::local_paste(input, &self.board.raw);
                    }
                    Destination::Application(app) => {
                        let Some(release) = board::paste(&app, &self.board.raw, generation) else {
                            self.trace
                                .event("paste_blocked", Some(pid), Some(generation));
                            if !CGPreflightPostEventAccess() {
                                self.history.needs_paste_access = true;
                                self.paste_problem(
                                    self.prefs.l("已复制，尚未授权", "Copied. Access required."),
                                );
                            }
                            return;
                        };
                        self.after(40, move |_| drop(release));
                    }
                }
                "paste_posted"
            }
        };
        self.trace.event(event, Some(pid), Some(generation));
    }

    fn paste_problem(&mut self, message: &'static str) {
        if !self.prefs.isolated && !self.history.win.visible() {
            self.history.win.show(false);
        }
        self.note(message);
    }
}
