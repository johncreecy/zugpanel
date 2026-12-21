// Show one frame on Linux framebuffer

mod arguments;
mod backlight;
mod hardware;
mod network;
mod reload;
mod screen;
mod system;
mod touch;

pub use arguments::{Action, HELP, parse_arguments};
pub use backlight::Backlight;
pub use hardware::{
    parse_board_model, parse_core_count, parse_cpu_name, parse_kilohertz, read_hardware_info,
};
pub use network::{DefaultRoute, parse_default_route, parse_first_name_server, read_network_info};
pub use reload::{wait_for_a_config_that_loads, watch_config};
pub use screen::Framebuffer;
pub use system::{
    CpuMeter, CpuTimes, cpu_used_percent, parse_cpu_temperature, parse_cpu_times, parse_hostname,
    parse_load_average, parse_memory_total_kilobytes, parse_memory_used_percent,
    parse_resident_kilobytes, parse_thread_count, parse_undervoltage, parse_uptime, read_hostname,
    read_process_status, read_system_info,
};
pub use touch::{Touch, watch_touch};

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant};

use screen::Info;
use tiny_skia::{Pixmap, PremultipliedColorU8};
use zugpanel_engine::{pixel_to_0rgb, pixel_to_rgb565};

/// Format each pixel is stored
/// These names come from the Linux kernels Direct Rendering Manager formats
#[derive(Clone, Copy)]
enum PixelFormat {
    /// 16 bits per pixel: 5 bits of red, 6 of green, 5 of blue.
    Rgb565,
    /// 32 bits per pixel: 8 unused bits, then 8 bits each of red, green and blue.
    Xrgb8888,
}

impl PixelFormat {
    fn bytes_per_pixel(self) -> usize {
        match self {
            PixelFormat::Rgb565 => 2,   // 16-bit format
            PixelFormat::Xrgb8888 => 4, // 32-bit format
        }
    }
}

/// How long the two steps of putting a frame on the screen took, drawing is timed by the caller
#[derive(Clone, Copy, Debug)]
pub struct FrameTimes {
    /// Turning the pixels into the format of the screen
    pub convert: Duration,
    /// Opening the screen and writing the bytes to it
    pub device_write: Duration,
}

/// Draw one frame and write it to the linux framebuffer
pub fn render(
    framebuffer: &Framebuffer,
    draw: impl FnOnce(u32, u32) -> Option<Pixmap>,
) -> Result<FrameTimes, Box<dyn Error>> {
    let info = framebuffer.read_info()?;

    let pixmap = draw(info.width, info.height).ok_or("draw callback returned no frame")?;

    let convert_started = Instant::now();
    let bytes = frame_bytes(&pixmap, &info)?;
    let convert = convert_started.elapsed();

    let write_started = Instant::now();

    let device_path = framebuffer.device_path();
    let mut device = OpenOptions::new()
        .write(true)
        .open(device_path)
        .map_err(|error| format!("could not open {}: {error}", device_path.display()))?;
    device.write_all(&bytes)?;

    Ok(FrameTimes {
        convert,
        device_write: write_started.elapsed(),
    })
}

/// Picks the pixel format from the bits per pixel the kernel reports.
fn pixel_format_for(bits_per_pixel: u32) -> Result<PixelFormat, String> {
    match bits_per_pixel {
        16 => Ok(PixelFormat::Rgb565),
        32 => Ok(PixelFormat::Xrgb8888),
        other => Err(format!("unsupported format: {other} bits")),
    }
}

/// Checks that the frame can be copied onto the screen as it is.
fn check_frame_fits_screen(
    pixmap: &Pixmap,
    info: &Info,
    pixel_format: PixelFormat,
) -> Result<(), String> {
    if pixmap.width() != info.width || pixmap.height() != info.height {
        return Err(format!(
            "the frame is {}x{} but the screen is {}x{}",
            pixmap.width(),
            pixmap.height(),
            info.width,
            info.height
        ));
    }

    let bytes_needed_per_row = info.width as usize * pixel_format.bytes_per_pixel();
    if info.stride < bytes_needed_per_row {
        return Err(format!(
            "the screen reports {} bytes per row but needs at least {bytes_needed_per_row}",
            info.stride
        ));
    }

    Ok(())
}

/// Writes one pixel into its bytes on the screen
type WritePixelFn = fn(&mut [u8], PremultipliedColorU8);

/// Writes one pixel as 2 bytes of RGB565
fn write_rgb565_pixel(screen_bytes: &mut [u8], pixel: PremultipliedColorU8) {
    let pixel_value = pixel_to_rgb565(pixel);
    screen_bytes.copy_from_slice(&pixel_value.to_le_bytes());
}

/// Writes one pixel as 4 bytes of 0RGB
fn write_0rgb_pixel(screen_bytes: &mut [u8], pixel: PremultipliedColorU8) {
    let pixel_value = pixel_to_0rgb(pixel);
    screen_bytes.copy_from_slice(&pixel_value.to_le_bytes());
}

/// Converts the frame into the format the linux framebuffer expects
fn frame_bytes(pixmap: &Pixmap, info: &Info) -> Result<Vec<u8>, Box<dyn Error>> {
    let pixel_format = pixel_format_for(info.bits_per_pixel)?;
    check_frame_fits_screen(pixmap, info, pixel_format)?;

    let bytes_per_pixel = pixel_format.bytes_per_pixel();
    let write_pixel: WritePixelFn = match pixel_format {
        PixelFormat::Rgb565 => write_rgb565_pixel,
        PixelFormat::Xrgb8888 => write_0rgb_pixel,
    };

    let total_bytes = info.stride * info.height as usize;
    let mut screen_bytes = vec![0u8; total_bytes];

    let pixels_per_row = info.width as usize;
    // row
    for (row_number, row_pixels) in pixmap.pixels().chunks(pixels_per_row).enumerate() {
        let row_start = row_number * info.stride;

        // col
        for (column_number, pixel) in row_pixels.iter().enumerate() {
            let pixel_start = row_start + column_number * bytes_per_pixel;
            let pixel_end = pixel_start + bytes_per_pixel;

            // pixel
            write_pixel(&mut screen_bytes[pixel_start..pixel_end], *pixel);
        }
    }

    Ok(screen_bytes)
}
