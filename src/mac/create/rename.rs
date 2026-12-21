//! Finder owns the entire rename session. Pastes never displays an editor,
//! supplies a new name, or commits a change on the user's behalf.
use super::*;
use files::CreatedFile;
use objc2_core_graphics::{CGEvent, CGEventFlags, CGPreflightPostEventAccess};
use source::finder::Selection;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(1800);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Desktop,
    Viewer,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Next {
    Wait,
    Reveal,
    Edit,
    Stop,
}
impl Stage {
    // Finder populates icon views asynchronously. A stack can hide an icon
    // altogether. Reveal at most once, then wait for the *exact* selection.
    fn next(self, age: Duration, selection: Selection) -> Next {
        if age >= TIMEOUT {
            return Next::Stop;
        }
        match selection {
            Selection::Exact => Next::Edit,
            Selection::Editing | Selection::Interrupted => Next::Stop,
            Selection::Pending if self == Self::Desktop && age >= Duration::from_millis(400) => {
                Next::Reveal
            }
            Selection::Pending => Next::Wait,
        }
    }
}
fn reveal(file: &CreatedFile) {
    if file.current() {
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url(file.path())]));
    }
}
fn allowed() -> bool {
    source::accessibility_trusted() && CGPreflightPostEventAccess()
}

pub struct FinderRename {
    file: CreatedFile,
    finder: R<NSRunningApplication>,
    stage: Stage,
    started: Instant,
}
impl FinderRename {
    fn prepare(file: CreatedFile) -> Option<Self> {
        let Some(finder) =
            NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns("com.apple.finder"))
                .firstObject()
        else {
            reveal(&file);
            return None;
        };
        let front = ui::front();
        if finder.isTerminated()
            || (front != finder.processIdentifier() && front != std::process::id() as i32)
        {
            return None;
        }
        // Without existing grants Finder still selects the file. The user can
        // press Return. Do not prompt, synthesize a global key or display a panel.
        if !allowed() {
            reveal(&file);
            return None;
        }
        let desktop = front == finder.processIdentifier()
            && NSSearchPathForDirectoriesInDomains(
                NSSearchPathDirectory::DesktopDirectory,
                NSSearchPathDomainMask::UserDomainMask,
                true,
            )
            .iter()
            .any(|d| file.path().parent() == Some(Path::new(&d.to_string())));
        let stage = if desktop {
            Stage::Desktop
        } else {
            reveal(&file);
            Stage::Viewer
        };
        Some(Self {
            file,
            finder,
            stage,
            started: Instant::now(),
        })
    }
    pub fn pid(&self) -> i32 {
        self.finder.processIdentifier()
    }
    fn post_return(&self) {
        let Some(down) = CGEvent::new_keyboard_event(None, 36, true) else {
            return;
        };
        let Some(up) = CGEvent::new_keyboard_event(None, 36, false) else {
            return;
        };
        let pid = self.pid();
        if !self.finder.isActive()
            || self.finder.isTerminated()
            || !self.file.current()
            || !allowed()
            || ui::front() != pid
        {
            return;
        }
        // A single unmodified Return only to the verified Finder process.
        // A second key would commit the name instead of starting the edit.
        for event in [down, up] {
            CGEvent::set_flags(Some(&event), CGEventFlags::empty());
            CGEvent::post_to_pid(pid, Some(&event));
        }
    }
}
impl App {
    pub(super) fn begin_rename(&mut self, file: CreatedFile) {
        self.finder_rename = if self.prefs.isolated || !file.current() {
            None
        } else {
            FinderRename::prepare(file)
        };
    }
    pub(in crate::mac) fn cancel_rename(&mut self) {
        self.finder_rename = None;
    }
    pub(in crate::mac) fn tick_rename(&mut self) {
        let Some(mut job) = self.finder_rename.take() else {
            return;
        };
        let pid = job.pid();
        let front = ui::front();
        if job.started.elapsed() >= TIMEOUT
            || self.capturing
            || !self.prefs.new_files
            || !job.file.current()
            || job.finder.isTerminated()
            || (front != pid && front != std::process::id() as i32)
            || !allowed()
        {
            return;
        }
        let selection = if front == pid {
            source::finder::selection(pid, job.file.path(), job.stage == Stage::Desktop)
        } else {
            Selection::Pending
        };
        match job.stage.next(job.started.elapsed(), selection) {
            Next::Stop => return,
            Next::Edit => {
                job.post_return();
                return;
            }
            Next::Reveal => {
                if ui::front() != pid {
                    return;
                }
                job.stage = Stage::Viewer;
                reveal(&job.file);
            }
            Next::Wait => (),
        }
        self.finder_rename = Some(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_rename_waits_for_real_selection_and_never_accepts_an_editor() {
        for s in [Stage::Desktop, Stage::Viewer] {
            assert_eq!(s.next(Duration::ZERO, Selection::Pending), Next::Wait);
            assert_eq!(s.next(Duration::ZERO, Selection::Exact), Next::Edit);
            for state in [Selection::Interrupted, Selection::Editing] {
                assert_eq!(s.next(Duration::from_millis(500), state), Next::Stop);
            }
            for state in [Selection::Pending, Selection::Exact] {
                assert_eq!(s.next(Duration::from_secs(2), state), Next::Stop);
            }
        }
    }
    #[test]
    fn a_hidden_desktop_icon_can_only_reveal_once() {
        let t = Duration::from_millis(405);
        assert_eq!(Stage::Desktop.next(t, Selection::Pending), Next::Reveal);
        assert_eq!(Stage::Viewer.next(t, Selection::Pending), Next::Wait);
        assert_eq!(Stage::Viewer.next(t, Selection::Exact), Next::Edit);
    }
}
