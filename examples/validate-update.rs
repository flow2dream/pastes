//! Offline Sparkle release check. Validate bytes with the checkout's trusted
//! key *before* mounting a private copy. Never launch a downloaded application.
#[cfg(target_os = "macos")]
mod mac {
    use objc2::{AnyThread, rc::Retained};
    use objc2_foundation::{
        NSData, NSDataBase64DecodingOptions, NSString, NSXMLDocument, NSXMLElement,
        NSXMLNodeOptions,
    };
    use pastes::Result;
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process::Command,
    };

    fn run(command: &mut Command) -> Result<String> {
        let out = command.output()?;
        if !out.status.success() {
            return Err(format!(
                "{} failed: {}",
                command.get_program().to_string_lossy(),
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_string())
    }
    fn property(path: &Path, key: &str) -> Result<String> {
        run(Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-", "--"])
            .arg(path))
    }
    fn decode(text: &str) -> Result<Vec<u8>> {
        let d = NSData::initWithBase64EncodedString_options(
            NSData::alloc(),
            &NSString::from_str(text),
            NSDataBase64DecodingOptions::empty(),
        )
        .ok_or("Invalid Base64")?;
        Ok(d.to_vec())
    }
    fn version(text: &str) -> Result<[u64; 3]> {
        let mut values = [0; 3];
        let parts: Vec<_> = text.split('.').collect();
        if parts.len() > 3 {
            return Err("Expected a numeric system version".into());
        }
        for (part, dest) in parts.iter().zip(&mut values) {
            *dest = part.parse()?;
        }
        Ok(values)
    }
    struct Release {
        title: String,
        build: String,
        display: String,
        minimum: String,
        bytes: usize,
        signature: Vec<u8>,
    }
    fn child(node: &NSXMLElement, name: &str) -> Option<Retained<NSXMLElement>> {
        node.elementsForName(&NSString::from_str(name))
            .firstObject()
    }
    fn parse(xml: &[u8], selected: Option<&str>) -> Result<Release> {
        let doc = NSXMLDocument::initWithData_options_error(
            NSXMLDocument::alloc(),
            &NSData::with_bytes(xml),
            NSXMLNodeOptions::NodeLoadExternalEntitiesNever,
        )
        .map_err(|e| e.localizedDescription().to_string())?;
        let root = doc.rootElement().ok_or("Missing RSS root")?;
        let channel = child(&root, "channel").ok_or("Missing channel")?;
        for item in channel.elementsForName(&NSString::from_str("item")).iter() {
            let value = |name: &str| {
                child(&item, name)
                    .and_then(|x| x.stringValue())
                    .map(|s| s.to_string().trim().to_owned())
            };
            for enclosure in item
                .elementsForName(&NSString::from_str("enclosure"))
                .iter()
            {
                let attr = |key: &str| {
                    enclosure
                        .attributeForName(&NSString::from_str(key))
                        .and_then(|x| x.stringValue())
                        .map(|s| s.to_string())
                };
                let url = attr("url").ok_or("Missing enclosure URL")?;
                if selected.is_some_and(|s| s != url) {
                    continue;
                }
                if !url.starts_with("https://") || url.len() < 9 {
                    return Err("Expected an HTTPS download URL".into());
                }
                return Ok(Release {
                    title: value("title").ok_or("Missing title")?,
                    minimum: value("sparkle:minimumSystemVersion")
                        .ok_or("Missing minimum system version")?,
                    display: attr("sparkle:shortVersionString")
                        .or_else(|| value("sparkle:shortVersionString"))
                        .ok_or("Missing display version")?,
                    build: attr("sparkle:version")
                        .or_else(|| value("sparkle:version"))
                        .ok_or("Missing build number")?,
                    bytes: attr("length").ok_or("Missing length")?.parse()?,
                    signature: decode(
                        &attr("sparkle:edSignature").ok_or("Missing Ed25519 signature")?,
                    )?,
                });
            }
        }
        Err("No matching appcast enclosure".into())
    }
    struct Volume {
        dir: PathBuf,
        mount: PathBuf,
        attached: bool,
    }
    impl Drop for Volume {
        fn drop(&mut self) {
            if self.attached
                && let Err(err) = self.detach()
            {
                eprintln!("Could not unmount {}: {err}", self.mount.display());
                return;
            }
            let _ = fs::remove_file(self.dir.join("verified.dmg"));
            let _ = fs::remove_dir(&self.mount);
            let _ = fs::remove_dir(&self.dir);
        }
    }
    impl Volume {
        fn attach(bytes: &[u8]) -> Result<Self> {
            let dir = env::temp_dir().join(format!("Pastes-Verify-{}", pastes::id()));
            pastes::ensure_private_folder(&dir)?;
            let mut volume = Self {
                mount: dir.join("volume"),
                dir,
                attached: false,
            };
            let path = volume.dir.join("verified.dmg");
            pastes::atomic_write(&path, bytes)?;
            run(Command::new("/usr/bin/hdiutil")
                .args([
                    "attach",
                    "-readonly",
                    "-nobrowse",
                    "-noautoopen",
                    "-mountpoint",
                ])
                .arg(&volume.mount)
                .arg(path))?;
            volume.attached = true;
            Ok(volume)
        }
        fn detach(&mut self) -> Result<()> {
            run(Command::new("/usr/bin/hdiutil")
                .arg("detach")
                .arg(&self.mount))?;
            self.attached = false;
            Ok(())
        }
    }
    fn check_bundle(root: &Path, release: &Release, key: &str) -> Result<()> {
        let mut apps = vec![];
        for entry in fs::read_dir(root)? {
            let f = entry?;
            if f.file_type()?.is_dir() && f.path().extension().is_some_and(|e| e == "app") {
                apps.push(f.path())
            }
        }
        let [app] = apps.as_slice() else {
            return Err("Expected exactly one application".into());
        };
        run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app))?;
        let plist = app.join("Contents/Info.plist");
        for (name, expected) in [
            ("CFBundleIdentifier", "com.pastes.app.pastes"),
            ("PASTESDevelopmentBuild", "false"),
            ("CFBundleVersion", release.build.as_str()),
            ("CFBundleShortVersionString", release.display.as_str()),
            ("SUPublicEDKey", key),
        ] {
            if property(&plist, name)? != expected {
                return Err(format!("Incorrect application metadata: {name}").into());
            }
        }
        if !release.title.contains(&release.display)
            || version(&release.minimum)? < version(&property(&plist, "LSMinimumSystemVersion")?)?
        {
            return Err(
                "Feed title or minimum system version does not match the application".into(),
            );
        }
        Ok(())
    }
    pub fn validate() -> Result<()> {
        let args: Vec<_> = env::args_os().skip(1).collect();
        if !(2..=3).contains(&args.len()) {
            return Err(
                "Usage: validate-update <appcast.xml> <archive.dmg> [enclosure-url]".into(),
            );
        }
        let path = Path::new(&args[1]);
        if path
            .extension()
            .is_none_or(|s| !s.eq_ignore_ascii_case("dmg"))
            || !path.is_file()
        {
            return Err("Expected a local DMG".into());
        }
        let selected = args
            .get(2)
            .map(|s| s.to_str().ok_or("Invalid enclosure URL"))
            .transpose()?;
        let release = parse(&fs::read(&args[0])?, selected)?;
        let bytes = fs::read(path)?;
        if release.bytes != bytes.len() {
            return Err("Archive length does not match appcast".into());
        }
        let key = property(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Info.plist"),
            "SUPublicEDKey",
        )?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, decode(&key)?)
            .verify(&bytes, &release.signature)
            .map_err(|_| "Untrusted Ed25519 signature")?;
        let mut volume = Volume::attach(&bytes)?;
        check_bundle(&volume.mount, &release, &key)?;
        volume.detach()?;
        println!(
            "Verified Pastes {} ({}), {} bytes, Ed25519 and macOS code signatures",
            release.display, release.build, release.bytes
        );
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn parses_project_feed() {
            let item = parse(include_bytes!("../appcast.xml"), None).unwrap();
            assert_eq!(item.signature.len(), 64);
            assert!(item.title.contains(&item.display));
            assert!(item.bytes > 0);
        }
        #[test]
        fn rejects_wrong_url_and_empty_data() {
            assert!(
                parse(
                    include_bytes!("../appcast.xml"),
                    Some("https://example.invalid/other.dmg")
                )
                .is_err()
            );
            assert!(decode("$").is_err());
            assert!(version("26.x").is_err());
            assert!(version("26.2").unwrap() < version("26.10").unwrap());
        }
    }
}
#[cfg(target_os = "macos")]
fn main() -> pastes::Result<()> {
    objc2::rc::autoreleasepool(|_| mac::validate())
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Release validation requires macOS.");
    std::process::exit(1);
}
