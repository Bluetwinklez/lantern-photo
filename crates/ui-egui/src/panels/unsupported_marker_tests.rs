// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! The mark a Layers panel row carries from the document: a warning on an adjustment Lantern Photo
//! keeps as imported but cannot render (#6541).

use lantern::layers::ui::tree::LayerTree;
use lantern_photo_doc::{Adjustment, Layer, LayerContent, LayerId};
use serde_json::json;

use crate::LanternPhotoApp;

#[test]
fn an_unsupported_adjustment_row_carries_a_warning_marker() {
    let mut s = lantern_photo_engine::Session::new();
    s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
    let plain = LayerId(s.execute("layer.new.layer", json!({"name": "plain"})).unwrap()["layer"].as_u64().unwrap());
    let mystery = Layer::new("Mystery", LayerContent::Adjustment(Adjustment::Unsupported { psd_key: "xyzw".into(), raw: vec![1, 2, 3].into() }));
    let mystery_id = mystery.id;
    s.edit("unsupported fixture", |doc, active| {
        doc.layers.push(mystery);
        *active = Some(mystery_id);
        Ok(())
    })
    .unwrap();
    let app = LanternPhotoApp::new(s, crate::Services::default());
    let tree = super::layers_tree::PhotoLayers::new(&app, app.session.active().unwrap(), &Default::default(), false, None);
    assert!(tree.info(&mystery_id).warning.is_some(), "the panel marks the row");
    assert!(tree.info(&plain).warning.is_none());
}

#[test]
fn an_enabled_opaque_psd_filter_marks_its_smart_object_row() {
    use lantern_photo_doc::SmartFilter;
    use lantern_photo_engine::smart_cmds::UNSUPPORTED_FILTER;

    for (enabled, visible) in [(false, true), (true, false), (true, true)] {
        let mut s = lantern_photo_engine::Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        let id = LayerId(s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap());
        s.edit("opaque filter fixture", |doc, _| {
            let LayerContent::Smart(sm) = &mut doc.layer_mut(id).unwrap().content else { panic!("a smart object") };
            sm.filters_enabled = enabled;
            sm.smart_filters = vec![SmartFilter {
                command: UNSUPPORTED_FILTER.into(),
                params: json!({}),
                blend: lantern_photo_color::BlendMode::Normal,
                opacity: 1.0,
                visible,
            }];
            Ok(())
        })
        .unwrap();
        let app = LanternPhotoApp::new(s, crate::Services::default());
        let tree = super::layers_tree::PhotoLayers::new(&app, app.session.active().unwrap(), &Default::default(), false, None);
        assert_eq!(tree.info(&id).warning.is_some(), enabled && visible);
    }
}
