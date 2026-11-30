//! Icons, embedded as SVG strings.

use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

macro_rules! icon {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        )
    };
}

const ICONS: &[(&str, &str)] = &[
    ("close", icon!(r#"<path d="M6 6l12 12M18 6L6 18"/>"#)),
    (
        "refresh",
        icon!(r#"<path d="M19.5 12a7.5 7.5 0 1 1-2.6-5.7M19.5 4v3.6h-3.6"/>"#),
    ),
    (
        "pin",
        icon!(r#"<path d="M9 3.5h6l-.8 6.2 3.3 3.3v1.5h-11V13l3.3-3.3zM12 14.5V21"/>"#),
    ),
    ("bolt", icon!(r#"<path d="M13 3l-7 10.5h5.5L10.5 21l7.5-10.5h-5.5z"/>"#)),
    (
        "mouse",
        icon!(r#"<rect x="6.5" y="3" width="11" height="18" rx="5.5"/><path d="M12 7v3.5"/>"#),
    ),
    (
        "headset",
        icon!(
            r#"<path d="M4.5 14.5V12a7.5 7.5 0 0 1 15 0v2.5"/><rect x="3" y="13.5" width="4.5" height="6.5" rx="2"/><rect x="16.5" y="13.5" width="4.5" height="6.5" rx="2"/>"#
        ),
    ),
    (
        "keyboard",
        icon!(
            r#"<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h.01M10.2 10h.01M13.8 10h.01M17.5 10h.01M8 14h8"/>"#
        ),
    ),
    (
        "battery",
        icon!(r#"<rect x="2.5" y="7.5" width="16.5" height="9" rx="2.5"/><path d="M22 10.8v2.4M6.5 11v2"/>"#),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, svg)| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| SharedString::from(*name)).collect())
    }
}
