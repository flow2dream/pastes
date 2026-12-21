//! AppKit lifecycle. Defer nested events (menus, modal panels, gestures) instead
//! of recursively borrowing mutable application state across Objective-C calls.
use super::*;
use block2::RcBlock;
use objc2::Message;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ptr::NonNull,
};
thread_local! {
    static APP:RefCell<Option<App>>=const{RefCell::new(None)};
    static QUEUE:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
    static RECORDING:Cell<bool>=const{Cell::new(false)};
    static READY:Cell<bool>=const{Cell::new(false)};
    static TESTING:Cell<bool>=const{Cell::new(false)};
}
pub fn recording(active: bool) {
    RECORDING.set(active)
}
pub(super) fn launching_from_finder() -> bool {
    QUEUE.with_borrow(|q| {
        q.iter()
            .any(|e| matches!(e, Event::NewFile(..) | Event::FolderService(_)))
    })
}
/// AppKit still posts desktop changes to hidden test windows. A real Space
/// switch or monitor reconfiguration must not tear down a synthetic capture.
/// Diagnostics can still exercise cancellation by sending events explicitly.
pub(super) fn desktop_notification(event: Event) {
    if !TESTING.get() {
        dispatch(event)
    }
}
pub fn dispatch(event: Event) {
    if !READY.get() {
        // Launch Services can deliver openURLs before didFinishLaunching.
        if matches!(event, Event::NewFile(..) | Event::FolderService(_)) {
            QUEUE.with_borrow_mut(|q| q.push_back(event))
        }
        return;
    }
    QUEUE.with_borrow_mut(|q| {
        if matches!(event, Event::Timer) && q.iter().any(|e| matches!(e, Event::Timer)) {
            return;
        }
        q.push_back(event)
    });
    APP.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else {
            return;
        };
        let Some(app) = state.as_mut() else { return };
        while let Some(e) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
            if let Err(error) = app.event(e) {
                app.error(error)
            }
            if app.quit {
                let temporary = app.prefs.isolated.then(|| app.folder.clone());
                let app = state.take();
                READY.set(false);
                drop(app);
                drop(state);
                if let Some(path) = temporary {
                    std::fs::remove_dir_all(path).expect("integration data cleanup");
                    println!("AppKit event loop, native input, menu callbacks and storage passed");
                }
                NSApplication::sharedApplication(mt()).terminate(None);
                break;
            }
        }
    });
}
define_class!(
    // SAFETY: all selectors are installed on the main run loop. Hub is owned by the
    // run() stack until termination and has no outstanding callbacks after teardown.
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    pub struct Hub;
    unsafe impl NSObjectProtocol for Hub {}
    unsafe impl NSApplicationDelegate for Hub {
        #[unsafe(method(application:openURLs:))]
        fn handle_urls(&self,_app:&NSApplication,urls:&NSArray<NSURL>){
            if urls.len()==1 && let Some(u)=urls.firstObject().and_then(|u|u.absoluteString())
                && let Some((kind,folder))=pastes::newfile::parse_request(&u.to_string())
                && create::trusted_sender() {
                dispatch(Event::NewFile(kind,folder))
            }
        }
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn started(&self, _note: &NSNotification) {
            let app = NSApplication::sharedApplication(mt());
            let isolated = TESTING.get();
            let path =
                isolated.then(|| std::env::temp_dir().join(format!("Pastes-AppKit-{}", pastes::id())));
            match App::start(self.retain(), isolated, path) {
                Ok(mut state) => {
                    state.setup();
                    if isolated {
                        diagnostics::event_loop(&mut state)
                    }
                    APP.with_borrow_mut(|s| *s = Some(state));
                    READY.set(true);
                    dispatch(Event::Timer);
                }
                Err(e) => {
                    if isolated {
                        eprintln!("Pastes integration failed: {e}");
                        std::process::exit(1)
                    }
                    ui::activate();
                    system::alert("Pastes", &e.to_string());
                    app.terminate(None)
                }
            }
        }
        #[unsafe(method(applicationWillTerminate:))]
        fn terminating(&self, _note: &NSNotification) {
            READY.set(false);
            APP.with(|slot| {
                if let Ok(mut state) = slot.try_borrow_mut() {
                    state.take();
                }
            });
        }
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _note: &NSNotification) {
            desktop_notification(Event::Active)
        }
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn screen(&self, _note: &NSNotification) {
            desktop_notification(Event::Rescreen)
        }
    }
    impl Hub {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            dispatch(Event::Timer)
        }
        #[unsafe(method(status:))]
        fn status(&self, _button: &NSStatusBarButton) {
            let right = NSApplication::sharedApplication(mt())
                .currentEvent()
                .is_some_and(|e| {
                    e.r#type() == NSEventType::RightMouseUp
                        || e.modifierFlags().contains(NSEventModifierFlags::Control)
                });
            dispatch(Event::Status(right))
        }
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            dispatch(Event::Menu(item.tag() as usize))
        }
        #[unsafe(method(space:))]
        fn space(&self, _n: &NSNotification) {
            desktop_notification(Event::Space)
        }
        #[unsafe(method(foreground:))]
        fn foreground(&self, n: &NSNotification) {
            let pid = n
                .userInfo()
                .and_then(|u| u.objectForKey(unsafe { NSWorkspaceApplicationKey }))
                .and_then(|a| {
                    a.downcast_ref::<NSRunningApplication>()
                        .map(|app| app.processIdentifier())
                })
                .unwrap_or_else(ui::front);
            desktop_notification(Event::Front(pid))
        }
        #[unsafe(method(createInPastesFolder:userData:error:))]
        fn new_file(&self,pb:&NSPasteboard,_data:Option<&NSString>,error:*mut *mut NSString){
            let files=board::files(pb);
            if let [dir]=files.as_slice() && dir.symlink_metadata().is_ok_and(|m|m.is_dir()){
                dispatch(Event::FolderService(dir.to_owned()))
            }else if !error.is_null(){unsafe{*error=R::autorelease_return(ns("请选择一个文件夹 / Select one folder"))}}
        }
        #[unsafe(method(copySelectionToPastes:userData:error:))]
        fn copy_files(&self, pb:&NSPasteboard, _data:Option<&NSString>, error:*mut *mut NSString) {
            Self::selection_service(pb,error,true)
        }
        #[unsafe(method(addToCaptureShelf:userData:error:))]
        fn service(&self, pb: &NSPasteboard, _data: Option<&NSString>, error: *mut *mut NSString) {
            Self::selection_service(pb,error,false)
        }
    }
);
impl Hub {
    fn selection_service(pb: &NSPasteboard, error: *mut *mut NSString, copy: bool) {
        let files = board::files(pb);
        if files.is_empty() {
            if !error.is_null() {
                unsafe {
                    *error = R::autorelease_return(ns("没有可用文件 / No files available"))
                }
            }
        } else if copy {
            dispatch(Event::CopyFiles(files))
        } else {
            dispatch(Event::Import(files, true))
        }
    }
    pub fn create() -> R<Self> {
        unsafe { msg_send![Self::alloc(mt()), init] }
    }
    pub fn timer(&self, interval: f64) -> R<NSTimer> {
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                interval,
                self,
                sel!(tick:),
                None,
                true,
            )
        }
    }
    fn menu_item(&self, title: &str, index: usize) -> R<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mt()),
                &ns(title),
                Some(sel!(chosen:)),
                &ns(""),
            )
        };
        unsafe { item.setTarget(Some(self)) };
        item.setTag(index as isize);
        item
    }
}
pub struct Hooks {
    pub status: R<NSStatusItem>,
    global: Option<R<AnyObject>>,
    local: Option<R<AnyObject>>,
    hub: R<Hub>,
}
impl Hooks {
    pub fn install(hub: &Hub, prefs: &Prefs) -> Self {
        let app = NSApplication::sharedApplication(mt());
        let status = NSStatusBar::systemStatusBar().statusItemWithLength(-1.);
        if let Some(button) = status.button(mt()) {
            // AppKit tints the 2x mask for the current menu bar background.
            if let Some(icon) = board::image(include_bytes!("../../assets/DuckTemplate.png")) {
                icon.setSize(NSSize::new(18., 18.));
                icon.setAccessibilityDescription(Some(&ns(prefs.display_name())));
                icon.setTemplate(true);
                button.setImage(Some(&icon))
            } else {
                button.setTitle(&ns("P"))
            }
            unsafe {
                button.setTarget(Some(hub));
                button.setAction(Some(sel!(status:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
            button.setToolTip(Some(&ns(prefs.display_name())));
        }
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        unsafe {
            center.addObserver_selector_name_object(
                hub,
                sel!(space:),
                Some(NSWorkspaceActiveSpaceDidChangeNotification),
                None,
            );
            center.addObserver_selector_name_object(
                hub,
                sel!(foreground:),
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
            );
            if !prefs.isolated {
                app.setServicesProvider(Some(hub));
            }
        }
        let global = if prefs.isolated {
            None
        } else {
            NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
                NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown,
                &RcBlock::new(|e: NonNull<NSEvent>| {
                    dispatch(Event::Outside(
                        unsafe { e.as_ref() }.r#type() == NSEventType::RightMouseDown,
                    ))
                }),
            )
        };
        let local = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::KeyDown,
                &RcBlock::new(|ptr: NonNull<NSEvent>| {
                    let event = ptr.as_ref();
                    let b = ui::binding(event);
                    let win = event
                        .window(mt())
                        .or_else(|| NSApplication::sharedApplication(mt()).keyWindow());
                    if win
                        .as_ref()
                        .and_then(|w| w.firstResponder())
                        .is_some_and(|v| {
                            v.downcast_ref::<NSTextView>()
                                .is_some_and(|text| text.hasMarkedText())
                        })
                    {
                        return ptr.as_ptr();
                    }
                    let key = win
                        .as_ref()
                        .and_then(|win| win.contentView())
                        .and_then(|v| {
                            if let Some(c) = v.downcast_ref::<ui::Canvas>() {
                                return c.identity();
                            }
                            v.subviews().iter().find_map(|v| {
                                v.downcast_ref::<ui::Canvas>().and_then(|c| c.identity())
                            })
                        });
                    if RECORDING.get() && key == Some(Id::Settings) {
                        dispatch(Event::Key(Id::Settings, b));
                        std::ptr::null_mut()
                    } else if key == Some(Id::Reader)
                        && (b.code == 53 || (b.mods == CMD && b.code == 13))
                    {
                        dispatch(Event::Press(Id::Reader, Cmd::Close));
                        std::ptr::null_mut()
                    } else if let Some(id) = key
                        && (matches!(id, Id::History | Id::Settings)
                            && ((id == Id::Settings
                                && b.mods == CMD
                                && panels::Page::shortcut(b.code).is_some())
                                || (b.mods == CMD && b.code == 13)
                                || b.code == 53
                                || b.code == 36
                                || b.code == 76))
                    {
                        dispatch(Event::Key(id, b));
                        std::ptr::null_mut()
                    } else {
                        ptr.as_ptr()
                    }
                }),
            )
        };
        edit_menu();
        Self {
            status,
            global,
            local,
            hub: hub.retain(),
        }
    }
    pub fn anchor(&self) -> Point {
        self.status
            .button(mt())
            .and_then(|b| b.window())
            .map_or_else(
                || rp(NSEvent::mouseLocation()),
                |w| {
                    let f = rr(w.frame());
                    pt(f.center().x, f.y)
                },
            )
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            if let Some(m) = self.global.take() {
                NSEvent::removeMonitor(&m)
            }
            if let Some(m) = self.local.take() {
                NSEvent::removeMonitor(&m)
            }
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .removeObserver(&self.hub);
            NSApplication::sharedApplication(mt()).setServicesProvider(None);
            NSStatusBar::systemStatusBar().removeStatusItem(&self.status);
        }
    }
}
fn edit_menu() {
    let main = NSMenu::new(mt());
    let root = NSMenuItem::new(mt());
    let edit = NSMenu::new(mt());
    for (title, key, action) in [
        ("Undo", "z", sel!(undo:)),
        ("Redo", "Z", sel!(redo:)),
        ("Cut", "x", sel!(cut:)),
        ("Copy", "c", sel!(copy:)),
        ("Paste", "v", sel!(paste:)),
        ("Select All", "a", sel!(selectAll:)),
    ] {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mt()),
                &ns(title),
                Some(action),
                &ns(key),
            )
        };
        edit.addItem(&item)
    }
    root.setSubmenu(Some(&edit));
    main.addItem(&root);
    NSApplication::sharedApplication(mt()).setMainMenu(Some(&main));
}
// Keep NSMenu's standard highlighting, keyboard tracking and accessibility.
pub(super) fn menu_symbol(cmd: &Cmd) -> Option<&'static str> {
    use pastes::library::Remove;
    Some(match cmd {
        Cmd::SearchHistory => "magnifyingglass",
        Cmd::ReadHistory(_) | Cmd::ReadShelf(_) | Cmd::ReadPicture | Cmd::ScreenText => {
            "text.viewfinder"
        }
        Cmd::Shot => "camera",
        Cmd::Shelf | Cmd::Return => "photo.stack",
        Cmd::NewAt(_, ext) => pastes::newfile::symbol(ext),
        Cmd::Import => "plus",
        Cmd::Settings => "gearshape",
        Cmd::Quit => "power",
        Cmd::LogShow => "waveform.path.ecg",
        Cmd::MediaCopy(_) | Cmd::CopyHistory(_) | Cmd::CopyFloat => "doc.on.doc",
        Cmd::CopyPaths(_) => "link",
        Cmd::RevealFiles(_) | Cmd::RevealMedia(_) => "folder",
        Cmd::AddFilesToShelf(_) => "photo.stack",
        Cmd::Paste(_) => "doc.on.clipboard",
        Cmd::PastePlain(_) | Cmd::SubmitPlain => "text.alignleft",
        Cmd::Pick(..) | Cmd::CopyPicks => "checklist",
        Cmd::MediaPin(_) | Cmd::PinHistory(_) => "pin",
        Cmd::Destroy | Cmd::DeleteHistory(_) | Cmd::Remove(_, Remove::One) => "trash",
        Cmd::Remove(_, Remove::Left) => "arrow.left.to.line",
        Cmd::Remove(_, Remove::Right) => "arrow.right.to.line",
        Cmd::Float(_) => "macwindow.on.rectangle",
        Cmd::Edit(_) | Cmd::EditFloat => "pencil.tip",
        Cmd::Open(_) => "arrow.up.forward.app",
        Cmd::Export(_) => "square.and.arrow.down",
        Cmd::Undo => "arrow.uturn.backward",
        _ => return None,
    })
}
impl App {
    pub fn menu(&mut self, id: Id, entries: Vec<(&str, Cmd)>, point: Option<Point>) {
        self.popup(id, entries, point, false);
    }
    /// Only the folder Service needs host-side keyboard tracking. Finder Sync
    /// handles both levels of its own menu without activating this app.
    pub(super) fn file_menu(&mut self, entries: Vec<(&str, Cmd)>) {
        self.popup(
            Id::History,
            entries,
            Some(rp(NSEvent::mouseLocation())),
            true,
        );
    }
    fn popup(
        &mut self,
        id: Id,
        entries: Vec<(&str, Cmd)>,
        point: Option<Point>,
        from_service: bool,
    ) {
        let menu = NSMenu::new(mt());
        menu.setAutoenablesItems(false);
        self.context.clear();
        for (title, cmd) in entries {
            if title.is_empty() {
                menu.addItem(&NSMenuItem::separatorItem(mt()));
                continue;
            }
            let item = self.hub.menu_item(title, self.context.len());
            if let Some(symbol) = menu_symbol(&cmd)
                && let Some(icon) =
                    NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), None)
            {
                icon.setTemplate(true);
                item.setImage(Some(&icon));
            }
            item.setEnabled(cmd != Cmd::Noop);
            menu.addItem(&item);
            self.context.push((id, cmd));
        }
        if from_service {
            if self.prefs.isolated {
                return;
            }
            ui::activate();
        }
        if let Some(p) = point {
            menu.popUpMenuPositioningItem_atLocation_inView(None, np(p), None);
        } else if let Some(hooks) = &self.hooks {
            #[allow(deprecated)]
            hooks.status.popUpStatusItemMenu(&menu);
        }
    }
}
pub fn run(testing: bool) {
    TESTING.set(testing);
    if testing {
        std::thread::spawn(|| {
            // The integration test includes the first local Vision request.
            // A cold model load can exceed 18s even when the run loop is live.
            std::thread::sleep(std::time::Duration::from_secs(45));
            eprintln!("AppKit integration timed out");
            std::process::exit(1);
        });
    }
    let app = NSApplication::sharedApplication(mt());
    let hub = Hub::create();
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.setDelegate(Some(ProtocolObject::from_ref(&*hub)));
    app.run();
}
