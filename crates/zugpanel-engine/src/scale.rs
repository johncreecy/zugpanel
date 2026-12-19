// The scale the frame that is being drawn is made at
// A screen smaller than the layout is drawn at its own size, so every size and position in the layout is multiplied by this
// Drawing happens on one thread, one frame at a time, so the scale of the frame is kept here instead of in every function

use std::cell::Cell;

use tiny_skia::Transform;

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// Sets the scale for the drawing that follows, 1.0 is the size of the layout
pub(crate) fn set(scale: f32) {
    SCALE.with(|cell| cell.set(scale));
}

/// The scale of the frame that is being drawn
pub(crate) fn get() -> f32 {
    SCALE.with(Cell::get)
}

/// Turns a position or a size in the layout into pixels of the screen
pub(crate) fn transform() -> Transform {
    let scale = get();
    Transform::from_scale(scale, scale)
}
