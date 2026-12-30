//! Finds out whether there is a newer version of the app. This is all that the app uses
//! the internet for, and only once the user has agreed.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, RichText};
use ureq::tls::{RootCerts, TlsConfig};

use crate::preview::RepaintOnDrop;
use crate::theme;
use crate::widgets::dialog;

/// The page of the latest release. GitHub redirects it to the page of that version.
const LATEST: &str = "https://github.com/TimMurphy/gridfinity-generator/releases/latest";
/// What the address of the page of a version starts with.
const VERSION_PAGE: &str = "https://github.com/TimMurphy/gridfinity-generator/releases/tag/v";
/// How long GitHub gets to answer.
const TIME_LIMIT: Duration = Duration::from_secs(10);
/// The longest reply to read, in bytes. It normally takes about 5,000.
const LONGEST_REPLY: usize = 32 * 1024;

/// What the user wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionCheck {
    /// They have not said yet, so it counts as no.
    Ask,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version([u32; 3]);

impl Version {
    /// Reads three whole numbers with points between them, and nothing else.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            // Numbers can also be read with a plus sign.
            let is_number = part.bytes().all(|b| b.is_ascii_digit());
            part.parse().ok().filter(|_| is_number)
        });
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self([major, minor, patch]) = self;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// The question, the check and its result.
#[derive(Default)]
pub struct NewVersion {
    /// Whether the question was closed without an answer. It comes back the next time
    /// that the app opens.
    is_put_off: bool,
    /// Set once the check has started, as one is enough.
    check: Option<Receiver<Version>>,
    found: Option<Version>,
}

impl NewVersion {
    /// Asks whether to check, over the rest of the window. Returns the answer once there
    /// is one.
    pub fn ask(&mut self, ctx: &egui::Context) -> Option<VersionCheck> {
        if self.is_put_off {
            return None;
        }
        let mut answer = None;
        self.is_put_off = dialog(ctx, "Check for new versions?", |ui| {
            ui.spacing_mut().item_spacing.y = 9.0;
            ui.label(
                "The app can check for a new version each time it opens, and show a link to it. \
                 It does not download or install anything.",
            );
            let details = "This asks GitHub for the latest version. Like any website, GitHub sees \
                           your IP address. The app sends nothing else about you or your computer. \
                           You can change your answer under Settings.";
            ui.label(RichText::new(details).color(theme::QUIET));
            ui.horizontal_wrapped(|ui| {
                for (name, choice) in [
                    ("Check for new versions", VersionCheck::On),
                    ("Do not check", VersionCheck::Off),
                ] {
                    if ui.button(name).clicked() {
                        answer = Some(choice);
                    }
                }
            });
        });
        answer
    }

    /// Checks in the background, once. Nothing is said if that fails, as there is
    /// nothing to do about it.
    pub fn check(&mut self, ctx: &egui::Context) {
        self.check_with(ctx, latest_page);
    }

    /// `latest_page` gives the address that GitHub has for the latest version.
    fn check_with(
        &mut self,
        ctx: &egui::Context,
        latest_page: impl FnOnce() -> Option<String> + Send + 'static,
    ) {
        let check = self.check.get_or_insert_with(|| {
            let (sender, receiver) = channel();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _repaint = RepaintOnDrop(ctx);
                let sender = sender;
                let page = latest_page();
                if let Some(version) = page.and_then(|page| newer(&page, env!("CARGO_PKG_VERSION")))
                {
                    // This only fails if the app has closed.
                    let _ = sender.send(version);
                }
            });
            receiver
        });
        // The message moves the plan, which must not happen while an item is dragged.
        if !ctx.input(|i| i.pointer.any_down())
            && let Ok(version) = check.try_recv()
        {
            self.found = Some(version);
        }
    }

    /// Shows a link if there is a newer version.
    pub fn show(&self, ui: &mut egui::Ui) {
        let Some(version) = self.found else { return };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Version {version} is available."));
            // Not an address from the reply.
            ui.hyperlink_to("See what is new and download it", LATEST)
                .on_hover_text(LATEST);
        });
    }
}

/// The version that a page is about, if it is newer than this one.
fn newer(page: &str, current: &str) -> Option<Version> {
    let version = Version::read(page.strip_prefix(VERSION_PAGE)?)?;
    (version > Version::read(current)?).then_some(version)
}

/// Asks GitHub where the page of the latest version is, without opening that page.
fn latest_page() -> Option<String> {
    // Tests must not use the internet.
    if cfg!(test) {
        return None;
    }
    let crypto = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .max_response_header_size(LONGEST_REPLY)
        .timeout_global(Some(TIME_LIMIT))
        // The same for everyone, without the version or the system.
        .user_agent("gridfinity-generator")
        .build()
        .new_agent();
    let reply = agent.head(LATEST).call().ok()?;
    let page = reply.headers().get("location")?;
    page.to_str().ok().map(str::to_owned)
}

#[cfg(test)]
pub mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    impl NewVersion {
        /// Checks with a made-up address for the latest version.
        pub fn check_for_test(&mut self, ctx: &egui::Context, version: &str) {
            let page = format!("{VERSION_PAGE}{version}");
            self.check_with(ctx, || Some(page));
        }

        pub fn has_checked(&self) -> bool {
            self.check.is_some()
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let is_newer = |latest: &str, current: &str| {
            newer(&format!("{VERSION_PAGE}{latest}"), current).is_some()
        };
        for (older, later) in [
            ("0.0.2", "0.0.3"),
            ("0.0.9", "0.0.10"),
            ("0.9.9", "0.10.0"),
            ("9.9.9", "10.0.0"),
        ] {
            assert!(is_newer(later, older), "{later}");
            assert!(!is_newer(older, later), "{older}");
            assert!(!is_newer(later, later), "{later}");
        }
        // The app has to be able to read its own version.
        assert!(is_newer("999.0.0", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn odd_replies_are_ignored() {
        for version in [
            "",
            "9",
            "9.9",
            "9.9.9.9",
            "9..9",
            "9.9.",
            "+9.9.9",
            "-9.9.9",
            " 9.9.9",
            "9.9.9-beta",
            "9.9.9/../..",
            "9.9.99999999999",
            "٩.9.9",
            "9.9.9\n",
        ] {
            let page = format!("{VERSION_PAGE}{version}");
            assert_eq!(newer(&page, "0.0.1"), None, "{version:?}");
        }
        for page in [
            "",
            "9.9.9",
            // Where GitHub goes if there are no releases.
            "https://github.com/TimMurphy/gridfinity-generator/releases",
            "https://example.com/TimMurphy/gridfinity-generator/releases/tag/v9.9.9",
            "http://github.com/TimMurphy/gridfinity-generator/releases/tag/v9.9.9",
        ] {
            assert_eq!(newer(page, "0.0.1"), None, "{page:?}");
        }
    }

    #[test]
    fn the_question_fits_in_the_smallest_window() {
        let size = crate::app::SMALLEST_WINDOW;
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            |ui, new: &mut NewVersion| {
                theme::apply(ui.ctx());
                new.ask(ui.ctx());
            },
            NewVersion::default(),
        );
        harness.run();
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size).shrink(8.0);
        for name in ["Close", "Check for new versions", "Do not check"] {
            let rect = harness.get_by_label(name).rect();
            assert!(window.contains_rect(rect), "{name} {rect:?}");
        }
    }
}
