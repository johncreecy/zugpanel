use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use zugpanel_engine::ScreenInfo;

use crate::backlight::Backlight;

const DEFAULT_FB_DEVICE: &str = "/dev/fb0";
// the kernel describes each framebuffer in a folder of this name, like /sys/class/graphics/fb0
const FB_SYSFS_FOLDER: &str = "/sys/class/graphics";

pub(crate) struct Info {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bits_per_pixel: u32,
    pub(crate) stride: usize,
}

/// One linux framebuffer, the device to draw on and the folder where the kernel describes it
///
/// Both are named from the same number, so /dev/fb1 is described by /sys/class/graphics/fb1
#[derive(Clone, Debug, PartialEq)]
pub struct Framebuffer {
    device_path: PathBuf,
    info_folder: PathBuf,
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self {
            device_path: PathBuf::from(DEFAULT_FB_DEVICE),
            info_folder: Path::new(FB_SYSFS_FOLDER).join("fb0"),
        }
    }
}

impl Framebuffer {
    /// The framebuffer at a device path like /dev/fb1
    /// The name of the device must be fb and a number
    ///
    /// TODO: support Direct Rendering Manager devices (/dev/dri/card0), for a system with no /dev/fb0
    /// They are not a block of memory to write to, a screen has to be set up and the frames flipped, so it is a second way to draw, not another path
    pub fn new(device_path: &str) -> Result<Self, String> {
        let device_path = Path::new(device_path.trim());

        let name = device_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();

        if !is_framebuffer_name(name) {
            return Err(format!(
                "{} is not a framebuffer, the name must be fb and a number, like /dev/fb0",
                device_path.display()
            ));
        }

        Ok(Self {
            info_folder: Path::new(FB_SYSFS_FOLDER).join(name),
            device_path: device_path.to_path_buf(),
        })
    }

    /// What the screen widget shows of this screen, the grid is for the caller to fill in
    pub fn read_screen_info(&self, backlight: Option<&Backlight>) -> ScreenInfo {
        let info = self.read_info().ok();

        ScreenInfo {
            size: info.as_ref().map(|info| (info.width, info.height)),
            bits_per_pixel: info.as_ref().map(|info| info.bits_per_pixel),
            brightness_percent: backlight.and_then(Backlight::percent),
            grid: None,
            device: Some(self.device_path.display().to_string()),
        }
    }

    pub(crate) fn device_path(&self) -> &Path {
        &self.device_path
    }

    // the size, format and row length of the screen, as the kernel says now
    pub(crate) fn read_info(&self) -> Result<Info, Box<dyn Error>> {
        let size = self.read_info_file("virtual_size")?;
        let (width, height) = get_size_from_linux(&size)?;
        let bits_per_pixel = self.read_info_file("bits_per_pixel")?.trim().parse()?;
        let stride = self.read_info_file("stride")?.trim().parse()?;

        Ok(Info {
            width,
            height,
            bits_per_pixel,
            stride,
        })
    }

    fn read_info_file(&self, file_name: &str) -> Result<String, String> {
        let path = self.info_folder.join(file_name);

        fs::read_to_string(&path).map_err(|error| {
            format!(
                "could not read {} for the framebuffer {}: {error}",
                path.display(),
                self.device_path.display()
            )
        })
    }
}

// fb followed by one or more digits
fn is_framebuffer_name(name: &str) -> bool {
    let Some(number) = name.strip_prefix("fb") else {
        return false;
    };

    !number.is_empty() && number.chars().all(|character| character.is_ascii_digit())
}

/// Get and parses the screen size from Linux
/// Format: expects string to be "1280,720"
fn get_size_from_linux(text: &str) -> Result<(u32, u32), String> {
    let trimmed_text = text.trim();

    let Some((width_text, height_text)) = trimmed_text.split_once(',') else {
        return Err(format!(
            "screen size {trimmed_text:?} parse failure, expected format: \"1280,720\""
        ));
    };

    let width = width_text
        .parse::<u32>()
        .map_err(|error| format!("screen width {width_text:?} is not a number: {error}"))?;
    let height = height_text
        .parse::<u32>()
        .map_err(|error| format!("screen height {height_text:?} is not a number: {error}"))?;

    Ok((width, height))
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // a folder like the one the kernel makes for a framebuffer, in the temp folder of this test run
    fn fake_info_folder(test_name: &str, size: &str, bits: &str, stride: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "zugpanel-fb-test-{}-{test_name}",
            std::process::id()
        ));
        if let Err(error) = fs::create_dir_all(&folder) {
            panic!("could not make {}: {error}", folder.display());
        }

        for (name, text) in [
            ("virtual_size", size),
            ("bits_per_pixel", bits),
            ("stride", stride),
        ] {
            if let Err(error) = fs::write(folder.join(name), text) {
                panic!("could not write {name}: {error}");
            }
        }

        folder
    }

    fn framebuffer_described_by(info_folder: PathBuf) -> Framebuffer {
        Framebuffer {
            device_path: PathBuf::from("/dev/fb7"),
            info_folder,
        }
    }

    #[test]
    fn the_default_is_the_first_framebuffer() {
        let framebuffer = Framebuffer::default();

        assert_eq!(framebuffer.device_path(), Path::new("/dev/fb0"));
        assert_eq!(
            framebuffer.info_folder,
            Path::new("/sys/class/graphics/fb0")
        );
        assert_eq!(Framebuffer::new("/dev/fb0"), Ok(framebuffer));
    }

    #[test]
    fn a_framebuffer_is_described_by_the_folder_of_the_same_number() {
        let framebuffer = match Framebuffer::new("/dev/fb1") {
            Ok(framebuffer) => framebuffer,
            Err(message) => panic!("{message}"),
        };

        assert_eq!(framebuffer.device_path(), Path::new("/dev/fb1"));
        assert_eq!(
            framebuffer.info_folder,
            Path::new("/sys/class/graphics/fb1")
        );
    }

    #[test]
    fn a_number_with_more_than_one_digit_is_accepted() {
        let framebuffer = match Framebuffer::new("/dev/fb12") {
            Ok(framebuffer) => framebuffer,
            Err(message) => panic!("{message}"),
        };

        assert_eq!(
            framebuffer.info_folder,
            Path::new("/sys/class/graphics/fb12")
        );
    }

    #[test]
    fn spaces_around_the_path_are_ignored() {
        assert_eq!(
            Framebuffer::new("  /dev/fb1 "),
            Framebuffer::new("/dev/fb1")
        );
    }

    #[test]
    fn something_that_is_not_a_framebuffer_name_is_refused() {
        for path in [
            "",
            "   ",
            "/dev/",
            "/dev/tty0",
            "/dev/fb",
            "/dev/fbx",
            "/dev/fb1a",
            "/dev/fb-1",
            "/dev/FB0",
            "/dev/dri/card0",
        ] {
            assert!(Framebuffer::new(path).is_err(), "{path:?} was accepted");
        }
    }

    #[test]
    fn the_refusal_says_what_a_framebuffer_name_looks_like() {
        let message = match Framebuffer::new("/dev/tty0") {
            Ok(_) => panic!("expected an error"),
            Err(message) => message,
        };

        assert!(message.contains("/dev/tty0"), "got: {message}");
        assert!(message.contains("fb and a number"), "got: {message}");
    }

    #[test]
    fn the_info_is_read_from_the_folder_of_the_framebuffer() {
        let folder = fake_info_folder("reads", "1024,768\n", "32\n", "4096\n");

        let info = match framebuffer_described_by(folder.clone()).read_info() {
            Ok(info) => info,
            Err(error) => panic!("{error}"),
        };

        assert_eq!(
            (info.width, info.height, info.bits_per_pixel, info.stride),
            (1024, 768, 32, 4096)
        );
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_missing_framebuffer_says_which_one_could_not_be_read() {
        let missing = std::env::temp_dir().join("zugpanel-fb-test-no-such-folder");

        let message = match framebuffer_described_by(missing).read_info() {
            Ok(_) => panic!("expected an error"),
            Err(error) => error.to_string(),
        };

        assert!(message.contains("/dev/fb7"), "got: {message}");
        assert!(message.contains("virtual_size"), "got: {message}");
    }

    #[test]
    fn a_size_that_is_not_two_numbers_is_refused() {
        let folder = fake_info_folder("bad-size", "1024x768", "32", "4096");

        let result = framebuffer_described_by(folder.clone()).read_info();

        assert!(result.is_err());
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_size_is_read_as_width_then_height() {
        assert_eq!(get_size_from_linux("1280,720\n"), Ok((1280, 720)));
    }
}
