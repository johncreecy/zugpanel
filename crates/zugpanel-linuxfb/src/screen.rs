use std::error::Error;
use std::fs;

const FB_SYSFS: &str = "/sys/class/graphics/fb0";

pub(crate) struct Info {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bits_per_pixel: u32,
    pub(crate) stride: usize,
}

pub(crate) fn read_info() -> Result<Info, Box<dyn Error>> {
    let size = fs::read_to_string(format!("{FB_SYSFS}/virtual_size"))?;
    let (width, height) = get_size_from_linux(&size)?;
    let bits_per_pixel = fs::read_to_string(format!("{FB_SYSFS}/bits_per_pixel"))?
        .trim()
        .parse()?;
    let stride = fs::read_to_string(format!("{FB_SYSFS}/stride"))?
        .trim()
        .parse()?;
    Ok(Info {
        width,
        height,
        bits_per_pixel,
        stride,
    })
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
