use std::error::Error;
use zugpanel_engine::{Theme, render};

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();

    zugpanel_mac::run(
        "zugpanel",
        1024,
        768,
        move |width, height| render(width, height, &theme),
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
}
