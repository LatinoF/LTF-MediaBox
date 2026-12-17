//! Icons for the notification area. Licenses are in assets/licenses.

pub struct TrayIcon {
    pub id: &'static str,
    pub name: &'static str,
    /// Opacity of every pixel, in each size of `SIZES` after another.
    mask: &'static [u8],
    /// Pictures for dark and for light backgrounds.
    pub light: &'static [u8],
    pub dark: &'static [u8],
}

const SIZES: [usize; 7] = [16, 20, 24, 28, 32, 40, 48];

macro_rules! icon {
    ($id:literal, $name:literal) => {
        TrayIcon {
            id: $id,
            name: $name,
            mask: include_bytes!(concat!("../assets/tray/", $id, ".mask")),
            light: include_bytes!(concat!("../assets/tray/", $id, "-light.png")),
            dark: include_bytes!(concat!("../assets/tray/", $id, "-dark.png")),
        }
    };
}

/// The first one is the default.
pub static TRAY_ICONS: [TrayIcon; 13] = [
    icon!("download", "Download"),
    icon!("circle", "Circle"),
    icon!("cloud", "Cloud"),
    icon!("arrow", "Arrow"),
    icon!("download-duotone", "Duotone download"),
    icon!("inbox", "Inbox"),
    icon!("box", "Box"),
    icon!("box-duotone", "Duotone box"),
    icon!("box-closed", "Closed box"),
    icon!("box-open", "Open box"),
    icon!("boxes", "Stacked boxes"),
    icon!("package", "Package"),
    icon!("package-down", "Package with arrow"),
];

pub fn find(id: &str) -> &'static TrayIcon {
    TRAY_ICONS
        .iter()
        .find(|icon| icon.id == id)
        .unwrap_or(&TRAY_ICONS[0])
}

impl TrayIcon {
    /// Size and opacities of the smallest picture that is large enough.
    pub fn mask(&self, wanted: usize) -> (usize, &'static [u8]) {
        let mut start = 0;
        for size in SIZES {
            let end = start + size * size;
            if size >= wanted || size == SIZES[SIZES.len() - 1] {
                return (size, &self.mask[start..end]);
            }
            start = end;
        }
        unreachable!()
    }
}
