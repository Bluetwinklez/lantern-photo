// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! #18327: with a text layer in a missing font selected, the Type options bar and the Character panel show its family
//! and style in square brackets (`[NoFontB]`, `[Bold]`). Installed fonts show plain names, and the brackets go away
//! once the font is replaced. A selection that mixes a missing and an installed font is not measured and keeps
//! today's plain names.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::LanternPhotoApp;
use crate::app::framework::BuildApp;

const MISSING: &str = "NoFontB";
const FAMILY: &str = "Font family";

/// A selected type layer in `font`'s Bold style.
fn app_with(font: &str) -> Box<LanternPhotoApp> {
    let mut app = LanternPhotoApp::new(lantern_photo_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({"width": 800, "height": 600})).unwrap();
    app.sync_views();
    app.ui.tool = crate::state::Tool::Type;
    let made = app.run("type.create", json!({"text": "Hello", "font": font, "fontStyle": "Bold", "size": 24, "x": 40, "y": 80})).unwrap();
    app.run("layer.select", json!({"layer": made["layer"], "mode": "replace"})).unwrap();
    app
}

/// Draws one surface of the type controls.
type Show = fn(&mut LanternPhotoApp, &mut egui::Ui);

fn harness(app: Box<LanternPhotoApp>, show: Show) -> Harness<'static, Box<LanternPhotoApp>> {
    // Wait for the font scan: while it runs the controls repaint every 100 ms and `Harness::run` gives up.
    let _ = lantern_photo_text::shared();
    let mut h = Harness::builder().with_context(app.ctx().clone()).with_size(vec2(1400.0, 1200.0)).with_max_steps(16).build_app(
        move |ui, app: &mut LanternPhotoApp| {
            ui.set_width(1200.0);
            show(app, ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn bar(app: &mut LanternPhotoApp, ui: &mut egui::Ui) {
    crate::type_tool::options_bar(app, ui);
}

fn panel(app: &mut LanternPhotoApp, ui: &mut egui::Ui) {
    crate::type_tool::character_panel(app, ui, false);
}

/// The family and style the surface shows; its style field is `style_label`.
fn shown(h: &Harness<'static, Box<LanternPhotoApp>>, style_label: &str) -> (String, String) {
    let value = |label: &str| h.get_by_role_and_label(Role::ComboBox, label).value().unwrap_or_default();
    (value(FAMILY), value(style_label))
}

/// Both surfaces with their style field's label.
const SURFACES: [(Show, &str); 2] = [(bar, "Set font style"), (panel, "Style")];

#[test]
fn a_missing_font_shows_its_family_and_style_in_brackets() {
    for (show, style) in SURFACES {
        let h = harness(app_with(MISSING), show);
        assert_eq!(shown(&h, style), (format!("[{MISSING}]"), "[Bold]".to_string()), "the {style:?} surface marks the missing font");
    }
}

#[test]
fn installed_and_replaced_fonts_show_without_brackets() {
    for (show, style) in SURFACES {
        let h = harness(app_with(lantern_photo_text::fonts::DEFAULT_FAMILY), show);
        let (family, face) = shown(&h, style);
        assert!(!family.starts_with('[') && !face.starts_with('['), "an installed font shows plain names: {family:?} {face:?}");

        let mut h = harness(app_with(MISSING), show);
        h.state_mut().run("type.replaceAllMissingFonts", json!({})).unwrap();
        h.run_steps(4);
        let (family, face) = shown(&h, style);
        assert!(!family.contains(MISSING), "the replacement family is shown: {family:?}");
        assert!(!family.starts_with('[') && !face.starts_with('['), "the replaced font shows plain names: {family:?} {face:?}");
    }
}
