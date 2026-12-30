use crate::controller::{Context, Outcome};
use huss_input::Key;

// Nine go from the highest of the ten steps to the lowest. An even number leaves shift lock as it was,
// because every Shift switches it.
const STEPS: usize = 10;

pub fn lower(context: &Context) -> Outcome {
    context.status("Setting Roblox to the lowest graphics");
    for _ in 0..STEPS {
        context.tap_with_shift(Key::F10)?;
    }
    Ok(())
}
