//! The menu bar icon: a music note whose flag is a speech bubble.

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_foundation::{NSData, NSSize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Listening,
    Lowered,
    Off,
}

impl Icon {
    pub fn image(self) -> Option<Retained<NSImage>> {
        let svg: &[u8] = match self {
            Icon::Listening => include_bytes!("../assets/menubar/listening.svg"),
            Icon::Lowered => include_bytes!("../assets/menubar/lowered.svg"),
            Icon::Off => include_bytes!("../assets/menubar/off.svg"),
        };
        let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(svg))?;
        image.setSize(NSSize::new(18.0, 18.0));
        // macOS picks the color, to suit the menu bar.
        image.setTemplate(true);
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_can_draw_every_icon() {
        for icon in [Icon::Listening, Icon::Lowered, Icon::Off] {
            let image = icon.image().unwrap_or_else(|| panic!("{icon:?} can't be read"));
            assert!(image.isValid() && image.TIFFRepresentation().is_some(), "{icon:?}");
        }
    }
}
