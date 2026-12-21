use std::fs;
use std::path::{Path, PathBuf};

const BACKLIGHT_FOLDER: &str = "/sys/class/backlight";

/// The backlight of a screen that has one, like the touchscreens on the DSI connector of a Pi
///
/// Brightness 0 turns the light off, the group `video` may write the file
/// A screen without a backlight, like an HDMI monitor, has none, it is only blanked
pub struct Backlight {
    brightness_path: PathBuf,
    max_brightness: u32,
    // what the brightness was before the light was turned off
    brightness_before: Option<u32>,
}

impl Backlight {
    /// The first backlight the system has, `None` when there is none
    pub fn find() -> Option<Self> {
        Self::find_in(Path::new(BACKLIGHT_FOLDER))
    }

    fn find_in(folder: &Path) -> Option<Self> {
        let mut folders: Vec<PathBuf> = fs::read_dir(folder)
            .ok()?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        // the same backlight is found every time
        folders.sort();

        folders.into_iter().find_map(|backlight_folder| {
            let max_brightness = read_number(&backlight_folder.join("max_brightness"))?;
            let brightness_path = backlight_folder.join("brightness");
            read_number(&brightness_path)?;

            Some(Self {
                brightness_path,
                max_brightness,
                brightness_before: None,
            })
        })
    }

    /// How bright the light is in percent of the most it can be
    /// A light that is off for the sleeping screen is as bright as it will be when it comes on
    pub fn percent(&self) -> Option<u8> {
        let brightness = self
            .brightness_before
            .or_else(|| read_number(&self.brightness_path))?;
        let percent = u64::from(brightness) * 100 / u64::from(self.max_brightness.max(1));

        u8::try_from(percent.min(100)).ok()
    }

    /// A panel that stopped while the light was off would leave the screen dark, a dark screen is turned on
    pub fn turn_on_if_dark(&mut self) -> Result<(), String> {
        if read_number(&self.brightness_path) == Some(0) {
            self.write(self.max_brightness)?;
        }

        Ok(())
    }

    /// Turns the light off, a light that is off already is left as it is
    pub fn turn_off(&mut self) -> Result<(), String> {
        let brightness = read_number(&self.brightness_path).unwrap_or(self.max_brightness);
        if brightness == 0 {
            return Ok(());
        }

        self.brightness_before = Some(brightness);
        self.write(0)
    }

    /// Turns the light on again, as bright as it was
    pub fn turn_on(&mut self) -> Result<(), String> {
        let brightness = self.brightness_before.take().unwrap_or(self.max_brightness);

        self.write(brightness.clamp(1, self.max_brightness.max(1)))
    }

    fn write(&self, brightness: u32) -> Result<(), String> {
        fs::write(&self.brightness_path, brightness.to_string()).map_err(|error| {
            format!(
                "could not set the backlight, {}: {error}",
                self.brightness_path.display()
            )
        })
    }
}

fn read_number(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), String>;

    // a folder like the system has it, with one backlight in it
    fn backlight_folder(
        name: &str,
        brightness: u32,
        max_brightness: u32,
    ) -> Result<PathBuf, String> {
        let folder = std::env::temp_dir().join(format!(
            "zugpanel-backlight-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&folder);
        let backlight = folder.join("10-0045");
        let made = || -> std::io::Result<()> {
            fs::create_dir_all(&backlight)?;
            fs::write(backlight.join("brightness"), brightness.to_string())?;
            fs::write(backlight.join("max_brightness"), max_brightness.to_string())
        };
        made().map_err(|error| error.to_string())?;

        Ok(folder)
    }

    fn brightness_in(folder: &Path) -> Option<u32> {
        read_number(&folder.join("10-0045").join("brightness"))
    }

    fn found_in(folder: &Path) -> Result<Backlight, String> {
        Backlight::find_in(folder).ok_or_else(|| String::from("no backlight found"))
    }

    #[test]
    fn a_system_without_a_backlight_has_none() {
        let folder = std::env::temp_dir().join("zugpanel-backlight-test-nothing-here");

        assert!(Backlight::find_in(&folder).is_none());
    }

    #[test]
    fn the_light_is_off_at_brightness_0_and_back_as_bright_as_it_was() -> TestResult {
        let folder = backlight_folder("off-and-on", 180, 255)?;
        let mut backlight = found_in(&folder)?;

        backlight.turn_off()?;
        assert_eq!(brightness_in(&folder), Some(0));

        backlight.turn_on()?;
        assert_eq!(brightness_in(&folder), Some(180));
        Ok(())
    }

    #[test]
    fn turning_it_off_twice_does_not_forget_how_bright_it_was() -> TestResult {
        let folder = backlight_folder("twice", 120, 255)?;
        let mut backlight = found_in(&folder)?;

        backlight.turn_off()?;
        backlight.turn_off()?;
        backlight.turn_on()?;

        assert_eq!(brightness_in(&folder), Some(120));
        Ok(())
    }

    #[test]
    fn the_brightness_is_given_in_percent_of_the_most_it_can_be() -> TestResult {
        let folder = backlight_folder("percent", 180, 255)?;
        let mut backlight = found_in(&folder)?;

        assert_eq!(backlight.percent(), Some(70));

        // a light that is off for sleep still says how bright it comes back
        backlight.turn_off()?;
        assert_eq!(backlight.percent(), Some(70));
        Ok(())
    }

    #[test]
    fn a_dark_screen_is_turned_on_as_bright_as_it_can_be() -> TestResult {
        let folder = backlight_folder("dark", 0, 255)?;
        let mut backlight = found_in(&folder)?;

        backlight.turn_on_if_dark()?;

        assert_eq!(brightness_in(&folder), Some(255));
        Ok(())
    }

    #[test]
    fn a_screen_that_is_lit_is_left_as_it_is() -> TestResult {
        let folder = backlight_folder("lit", 90, 255)?;
        let mut backlight = found_in(&folder)?;

        backlight.turn_on_if_dark()?;

        assert_eq!(brightness_in(&folder), Some(90));
        Ok(())
    }
}
