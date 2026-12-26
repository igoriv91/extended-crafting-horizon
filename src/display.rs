//! Items floating above blocks.
use mod_api::{BlockEntityDrawContext, ClientHost, ItemDisplayContext, ItemStack};

/// Draws the stack turning and bobbing, `height` blocks above the block's foot.
pub fn hover(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    stack: Option<&ItemStack>,
    height: f32,
) {
    let Some(stack) = stack else {
        return;
    };
    // The original counts time in steps of 800 ms and turns 40 degrees in each.
    let time = (draw.animation_time() / 0.8 % 360.0) as f32;
    let scale = if host.item_block(stack.item()).is_some() {
        0.55
    } else {
        0.35
    };
    draw.push();
    draw.translate([
        0.5,
        height + (time % std::f32::consts::TAU).sin() * 0.065,
        0.5,
    ]);
    draw.rotate_about([0.0, 1.0, 0.0], time * 40.0 % 360.0, [0.0; 3]);
    draw.scale([scale; 3]);
    draw.item(stack, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}
