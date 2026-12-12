use std::error::Error;

use zugpanel_engine::{Theme, render};

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();

    zugpanel_linuxfb::render(move |width, height| render(width, height, &theme))?;

    loop {
        std::thread::park();
    }
}
