// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! The Modifier Keys panel: latching Shift, ⌘ and ⌥ for touch and pen users. Code that needs the held modifiers reads
//! `lantern::ui::runtime::pointer::mods(ctx)`, which includes the latched keys.

use lantern::ui::contract::Bind;
use lantern::ui::patterns::panels::ModifierKeysPanel;

use crate::LanternPhotoApp;

/// The Modifier Keys panel body: its buttons latch into `ShellUi::latched`, which `frame_input` hands to the
/// framework as `FrameInput::latched`.
pub(crate) fn panel(app: &mut LanternPhotoApp, ui: &mut egui::Ui) {
    ModifierKeysPanel::new(Bind::bound(&mut app.ui.shell.latched)).show(ui);
}
