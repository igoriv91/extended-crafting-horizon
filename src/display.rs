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
    let (degrees, rise) = crate::rules::hover(draw.animation_time());
    let scale = if host.item_block(stack.item()).is_some() {
        0.55
    } else {
        0.35
    };
    draw.push();
    draw.translate([0.5, height + rise, 0.5]);
    draw.rotate_about([0.0, 1.0, 0.0], degrees, [0.0; 3]);
    draw.scale([scale; 3]);
    draw.item(stack, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}
