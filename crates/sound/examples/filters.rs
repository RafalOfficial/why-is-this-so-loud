//! The two halves of every paired headset and whether they are connected. Reads only: nothing is asked of the headset.
use sound::nodes;

fn main() {
    base::win::com();
    for h in nodes::headsets(sound::hear::adapter()) {
        println!("{} {} vendor {:04x} product {:04x} connected {} battery {:?} call mode {:?}", h.name, base::log::mask(h.address), h.vendor, h.product, h.connected, h.battery, h.call_mode);
        for (half, id) in nodes::filters(h.container) {
            // The name of a filter has the address in it, so only its kind is shown.
            println!("  {half:?}: {} | connected: {:?}", id.split('#').next().unwrap_or("").trim_start_matches(r"{2}.\\?\"), nodes::is_up(&id));
        }
        println!("  together: {:?}", nodes::halves_up(h.container));
    }
}
