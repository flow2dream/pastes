//! A menu-only Finder Sync extension. It has no clipboard, history, or
//! document I/O. The host verifies this extension before creating the file.
#[cfg(target_os = "macos")]
mod finder {
    use dispatch2::run_on_main;
    use objc2::{
        ClassType, MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send,
        rc::{Allocated, Retained as R},
        runtime::{AnyClass, AnyObject},
        sel,
    };
    use objc2_app_kit::{NSImage, NSMenu, NSMenuItem, NSWorkspace, NSWorkspaceOpenConfiguration};
    use objc2_foundation::*;
    use pastes::finder_switch::MenuState;
    use pastes::newfile::{self, QUICK_COUNT, TYPES, parse_request, request_url};
    use std::{
        ffi::{CString, c_char},
        path::{Path, PathBuf},
    };

    #[link(name = "FinderSync", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "extension")]
    unsafe extern "C" {
        fn NSExtensionMain(argc: i32, argv: *const *const c_char) -> i32;
    }
    extern_class!(
        #[unsafe(super=NSObject)]
        struct FIFinderSync;
    );
    unsafe impl NSObjectProtocol for FIFinderSync {}
    fn ns(v: &str) -> R<NSString> {
        NSString::from_str(v)
    }
    fn store_menu_setting(enabled: bool) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(!enabled, &ns("hideNewFileMenu"));
    }
    fn menu_enabled() -> bool {
        static STATE: std::sync::OnceLock<Option<MenuState>> = std::sync::OnceLock::new();
        let state = STATE.get_or_init(|| {
            let id = NSBundle::mainBundle().bundleIdentifier()?.to_string();
            MenuState::observe(id.strip_suffix(".finder")?, store_menu_setting)
        });
        state
            .as_ref()
            .and_then(MenuState::current)
            .unwrap_or_else(|| {
                !NSUserDefaults::standardUserDefaults().boolForKey(&ns("hideNewFileMenu"))
            })
    }
    fn chinese() -> bool {
        NSLocale::preferredLanguages()
            .firstObject()
            .is_some_and(|s| s.to_string().starts_with("zh"))
    }
    fn title() -> &'static str {
        if chinese() {
            "新建文件"
        } else {
            "New File"
        }
    }
    fn controller() -> R<AnyObject> {
        let cls = AnyClass::get(c"FIFinderSyncController").expect("Finder Sync controller");
        unsafe { msg_send![cls, defaultController] }
    }
    fn directory(item: &NSURL) -> Option<PathBuf> {
        if !item.isFileURL()
            || item
                .host()
                .is_some_and(|v| !matches!(v.to_string().as_str(), "" | "localhost"))
        {
            return None;
        }
        let path = PathBuf::from(item.path()?.to_string());
        (path.is_absolute() && item.hasDirectoryPath()).then_some(path)
    }
    fn destination(
        kind: usize,
        selected: Option<&NSArray<NSURL>>,
        target: Option<&NSURL>,
    ) -> Option<PathBuf> {
        match kind {
            // An item menu must address the selected folder itself, never
            // silently change to its parent when a file was selected.
            0 => {
                let selection = selected?;
                if selection.len() != 1 {
                    return None;
                }
                directory(&*selection.firstObject()?)
            }
            1..=3 => target.and_then(directory),
            _ => None,
        }
    }
    fn context(kind: usize) -> Option<PathBuf> {
        let c = controller();
        let selected: Option<R<NSArray<NSURL>>> = unsafe { msg_send![&*c, selectedItemURLs] };
        let target: Option<R<NSURL>> = unsafe { msg_send![&*c, targetedURL] };
        destination(kind, selected.as_deref(), target.as_deref())
    }
    fn host(app_extension: &Path) -> Option<&Path> {
        let app = app_extension.ancestors().nth(3)?;
        (app.extension()? == "app" && app_extension.parent()? == app.join("Contents/PlugIns"))
            .then_some(app)
    }
    // Keep these tags distinct from the legacy clipboard and chooser actions.
    const FIRST_FORMAT_TAG: usize = 1001;
    fn more_title() -> &'static str {
        if chinese() {
            "更多格式"
        } else {
            "More Formats"
        }
    }
    // Finder asks for menus and toolbar images on its XPC queue as well as
    // on the main thread. Only the Finder callback may take the completed
    // reply. No Rust code inspects it or changes it on the calling queue.
    struct FinderReply<T>(T);
    // SAFETY: these are owned, finished replies passed directly to objc2's
    // autorelease-return bridge. AppKit construction stays on the main thread.
    unsafe impl Send for FinderReply<R<NSMenu>> {}
    unsafe impl Send for FinderReply<Option<R<NSImage>>> {}

    fn menu_reply(kind: usize, dir: Option<PathBuf>) -> Option<R<NSMenu>> {
        let dir = dir?;
        if kind > 3 {
            return None;
        }
        Some(run_on_main(move |mtm| FinderReply(make_menu(mtm, kind, &dir))).0)
    }

    fn set_symbol(item: &NSMenuItem, name: &str) {
        if let Some(img) =
            NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)
        {
            img.setTemplate(true);
            item.setImage(Some(&img));
        }
    }
    fn make_menu(mtm: MainThreadMarker, kind: usize, dir: &Path) -> R<NSMenu> {
        let sub = NSMenu::new(mtm);
        let more = NSMenu::new(mtm);
        sub.setAutoenablesItems(false);
        more.setAutoenablesItems(false);
        let en = !chinese();
        for (index, &ext) in TYPES.iter().enumerate() {
            let menu = if index < QUICK_COUNT { &sub } else { &more };
            if newfile::separator_before(ext) {
                menu.addItem(&NSMenuItem::separatorItem(mtm))
            }
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &ns(newfile::label(ext, en)),
                    Some(sel!(compose:)),
                    &ns(""),
                )
            };
            // A single index space across both menus also works when Finder
            // sends only the tag, without the represented object.
            item.setTag((FIRST_FORMAT_TAG + kind * 100 + index) as isize);
            unsafe { item.setRepresentedObject(Some(&ns(&request_url(ext, dir)))) };
            set_symbol(&item, newfile::symbol(ext));
            menu.addItem(&item);
        }
        // Finder expands the submenu itself. Only the leaves can start the host.
        sub.addItem(&NSMenuItem::separatorItem(mtm));
        let formats = NSMenuItem::new(mtm);
        formats.setTitle(&ns(more_title()));
        formats.setSubmenu(Some(&more));
        set_symbol(&formats, "ellipsis.circle");
        sub.addItem(&formats);
        if kind == 3 {
            return sub;
        }
        let menu = NSMenu::new(mtm);
        let parent = NSMenuItem::new(mtm);
        parent.setTitle(&ns(title()));
        parent.setSubmenu(Some(&sub));
        if let Some(icon) = icon(mtm) {
            parent.setImage(Some(&icon))
        }
        menu.addItem(&parent);
        menu
    }
    fn icon(_mtm: MainThreadMarker) -> Option<R<NSImage>> {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &ns("doc.badge.plus"),
            Some(&ns(title())),
        )?;
        image.setTemplate(true);
        Some(image)
    }
    fn toolbar_icon() -> Option<R<NSImage>> {
        run_on_main(|mtm| FinderReply(icon(mtm))).0
    }
    fn request(
        item: &NSMenuItem,
        context: impl FnOnce(usize) -> Option<PathBuf>,
    ) -> Option<String> {
        let tag = usize::try_from(item.tag())
            .ok()?
            .checked_sub(FIRST_FORMAT_TAG)?;
        let kind = tag / 100;
        if kind > 3 {
            return None;
        }
        let &ext = TYPES.get(tag % 100)?;
        if let Some(data) = item.representedObject()
            && let Some(value) = data.downcast_ref::<NSString>()
        {
            let value = value.to_string();
            let (ty, _) = parse_request(&value)?;
            return (ty == ext).then_some(value);
        }
        Some(request_url(ext, &context(kind)?))
    }
    fn send(item: &NSMenuItem) {
        if !menu_enabled() {
            return;
        }
        let path = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
        let Some(host) = host(&path) else { return };
        let Some(v) = request(item, context) else {
            return;
        };
        let Some(url) = NSURL::URLWithString(&ns(&v)) else {
            return;
        };
        let app = NSURL::fileURLWithPath_isDirectory(&ns(&host.to_string_lossy()), true);
        let config = NSWorkspaceOpenConfiguration::configuration();
        config.setAddsToRecentItems(false);
        // Keep Finder and the clicked window in front for inline renaming.
        config.setActivates(false);
        NSWorkspace::sharedWorkspace()
            .openURLs_withApplicationAtURL_configuration_completionHandler(
                &NSArray::from_retained_slice(&[url]),
                &app,
                &config,
                None,
            );
    }
    define_class!(
        #[unsafe(super=FIFinderSync)]
        #[name="PastesFinderSync"]
        struct Extension;
        unsafe impl NSObjectProtocol for Extension {}
        impl Extension {
            #[unsafe(method_id(init))]
            fn init(this: Allocated<Self>) -> R<Self> {
                let this = this.set_ivars(());
                let obj: R<Self> = unsafe { msg_send![super(this), init] };
                // Cache changes even when no context menu is currently open.
                menu_enabled();
                // Finder supplies context menus under this URL. This extension
                // neither enumerates files nor requests badges or handles changes.
                let dirs = NSSet::from_retained_slice(&[NSURL::fileURLWithPath_isDirectory(&ns("/"), true)]);
                unsafe { let _: () = msg_send![&*controller(), setDirectoryURLs: &*dirs]; }
                obj
            }
            #[unsafe(method_id(menuForMenuKind:))]
            fn menu(&self, kind: usize) -> Option<R<NSMenu>> {
                // Read Finder's transient selection on the request queue.
                if menu_enabled() { menu_reply(kind, context(kind)) } else { None }
            }
            #[unsafe(method(compose:))]
            fn compose(&self, sender: &AnyObject) {
                // Keep the action's Finder context alive until the main thread
                // has read the menu item. This also works for main-thread calls.
                unsafe {
                    self.performSelectorOnMainThread_withObject_waitUntilDone(
                        sel!(composeOnMain:), Some(sender), true,
                    );
                }
            }
            #[unsafe(method(composeOnMain:))]
            fn compose_on_main(&self, sender: &AnyObject) {
                if let Some(item) = sender.downcast_ref::<NSMenuItem>() {
                    send(item)
                }
            }
            #[unsafe(method_id(toolbarItemName))]
            fn name(&self) -> R<NSString> { ns(title()) }
            #[unsafe(method_id(toolbarItemToolTip))]
            fn tooltip(&self) -> R<NSString> {
                ns(if chinese() { "通过 Pastes 新建文件" } else { "New file with Pastes" })
            }
            #[unsafe(method_id(toolbarItemImage))]
            fn image(&self) -> Option<R<NSImage>> {
                toolbar_icon()
            }
        }
    );
    // Run the same menu builder on both callback paths. A plain Rust test
    // worker has no main run loop, so this lives in the native --self-test.
    fn check_menus() {
        use std::time::{Duration, Instant};
        let folder = Path::new("/Users/Demo/My Folder/中文 #1");
        let target = NSURL::fileURLWithPath_isDirectory(&ns("/Users/Demo/My Folder"), true);
        let selected = NSArray::from_retained_slice(&[NSURL::fileURLWithPath_isDirectory(
            &ns(folder.to_str().unwrap()),
            true,
        )]);
        let file = NSArray::from_retained_slice(&[NSURL::fileURLWithPath_isDirectory(
            &ns("/tmp/abc.txt"),
            false,
        )]);
        assert!(destination(0, Some(&file), Some(&target)).is_none());
        assert!(destination(0, None, Some(&target)).is_none());
        assert!(menu_reply(1, None).is_none());
        assert!(menu_reply(4, Some(folder.to_owned())).is_none());
        assert!(menu_reply(3, None).is_none());
        let dirs: [PathBuf; 4] = std::array::from_fn(|kind| {
            let dir = destination(kind, Some(&selected), Some(&target)).unwrap();
            assert_eq!(
                dir,
                if kind == 0 {
                    folder
                } else {
                    folder.parent().unwrap()
                }
            );
            dir
        });
        let jobs = dirs.clone();
        let worker = std::thread::spawn(move || {
            objc2::rc::autoreleasepool(|_| {
                assert!(MainThreadMarker::new().is_none());
                let icon = FinderReply(toolbar_icon());
                let menus = jobs
                    .into_iter()
                    .enumerate()
                    .map(|(kind, dir)| FinderReply(menu_reply(kind, Some(dir)).unwrap()))
                    .collect::<Vec<_>>();
                (icon, menus)
            })
        });
        let start = Instant::now();
        while !worker.is_finished() {
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Finder callback stalled"
            );
            NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));
        }
        let (icon, replies) = worker.join().unwrap();
        assert!(icon.0.is_some());
        assert_eq!(replies.len(), dirs.len());
        for (kind, (dir, reply)) in dirs.into_iter().zip(replies).enumerate() {
            for menu in [reply.0, menu_reply(kind, Some(dir.clone())).unwrap()] {
                let sub = if kind == 3 {
                    menu
                } else {
                    let parent = menu.itemAtIndex(0).unwrap();
                    assert_eq!(parent.title().to_string(), title());
                    parent.submenu().unwrap()
                };
                let mut direct = sub
                    .itemArray()
                    .iter()
                    .filter(|item| !item.isSeparatorItem())
                    .collect::<Vec<_>>();
                assert_eq!(direct.len(), QUICK_COUNT + 1);
                let parent = direct.pop().unwrap();
                assert_eq!(parent.title().to_string(), more_title());
                assert!(parent.isEnabled() && parent.image().is_some());
                assert_ne!(parent.action(), Some(sel!(compose:)));
                assert!(request(&parent, |_| panic!("submenu must not dispatch")).is_none());
                let more = parent
                    .submenu()
                    .expect("Finder-native More Formats submenu");
                let nested = more.itemArray();
                let items = direct
                    .into_iter()
                    .chain(nested.iter().filter(|item| !item.isSeparatorItem()))
                    .collect::<Vec<_>>();
                assert_eq!(items.len(), TYPES.len());
                for (item, &ext) in items.into_iter().zip(TYPES) {
                    assert!(item.isEnabled() && item.submenu().is_none());
                    assert!(item.image().is_some(), "missing icon for {ext}");
                    assert_eq!(item.title().to_string(), newfile::label(ext, !chinese()));
                    assert_eq!(item.action(), Some(sel!(compose:)));
                    let expected = Some((ext, dir.clone()));
                    let req = request(&item, |_| panic!("unexpected context lookup")).unwrap();
                    assert_eq!(parse_request(&req), expected);
                    // Finder on macOS 27 sends the tag without representedObject.
                    unsafe { item.setRepresentedObject(None) };
                    assert!(request(&item, |_| None).is_none());
                    let req = request(&item, |menu_kind| {
                        assert_eq!(menu_kind, kind);
                        Some(dir.clone())
                    })
                    .unwrap();
                    assert_eq!(parse_request(&req), expected);
                    // Tags from the removed clipboard and chooser must do nothing.
                    for old in [3, 6] {
                        item.setTag((kind * 100 + old) as isize);
                        assert!(request(&item, |_| Some(dir.clone())).is_none());
                    }
                }
            }
        }
    }
    fn check() {
        let key = format!("com.pastes.menu-check.{}", pastes::id());
        let publisher = MenuState::host(&key).expect("test preference publisher");
        assert!(publisher.publish(false));
        let ext = MenuState::observe(&key, |_| {}).expect("test preference reader");
        assert_eq!(ext.current(), Some(false));
        assert!(publisher.publish(true));
        assert_eq!(ext.current(), Some(true));
        assert!(publisher.publish(false));
        assert_eq!(ext.current(), Some(false));
        check_menus();
        assert_eq!(
            host(Path::new("/Demo.app/Contents/PlugIns/Finder.appex")),
            Some(Path::new("/Demo.app"))
        );
        println!(
            "Finder Sync main and background menus passed (4 contexts, 4 quick + 17 nested formats, payload and tag-only replies)"
        );
    }
    pub(super) fn run() -> i32 {
        // Load the Objective-C superclass before registering the Rust subclass.
        if let Some(b) =
            NSBundle::bundleWithPath(&ns("/System/Library/Frameworks/FinderSync.framework"))
        {
            let _ = unsafe { b.loadAndReturnError() };
        }
        let _ = Extension::class();
        if std::env::args_os()
            .nth(1)
            .is_some_and(|s| s == "--self-test")
        {
            check();
            return 0;
        }
        use std::os::unix::ffi::OsStrExt;
        let args = std::env::args_os()
            .map(|a| CString::new(a.as_os_str().as_bytes()).unwrap())
            .collect::<Vec<_>>();
        let mut argv = args.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();
        argv.push(std::ptr::null());
        unsafe { NSExtensionMain(args.len() as i32, argv.as_ptr()) }
    }
}
#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(objc2::rc::autoreleasepool(|_| finder::run()))
}
#[cfg(not(target_os = "macos"))]
fn main() {}
