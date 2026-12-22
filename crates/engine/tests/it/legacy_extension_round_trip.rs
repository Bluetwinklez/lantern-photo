//! Save As can write the legacy `.pcraft` extension, and the file opens again as the same document.
use lantern_photo_engine::Session;
use serde_json::json;

#[test]
fn a_document_saved_with_the_legacy_extension_opens_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 12, "height": 7, "name": "Round trip"})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    s.execute("paint.gradient", json!({"from": [0, 0], "to": [12, 7], "colors": ["#ff0000", "#0000ff"]})).unwrap();
    let layers = s.active().unwrap().doc.layers.len();

    let legacy = dir.path().join("legacy.pcraft");
    let current = dir.path().join("current.lphoto");
    s.execute("file.saveACopy", json!({"path": legacy.to_string_lossy()})).unwrap();
    s.execute("file.saveACopy", json!({"path": current.to_string_lossy()})).unwrap();
    let (old, new) = (std::fs::read(&legacy).unwrap(), std::fs::read(&current).unwrap());
    assert!(!old.is_empty());
    assert_eq!(old[..4], new[..4], "the legacy extension holds the same native container");

    let mut t = Session::new();
    t.execute("file.openAs", json!({"path": legacy.to_string_lossy()})).unwrap();
    let doc = &t.active().unwrap().doc;
    assert_eq!((doc.size.width, doc.size.height), (12, 7));
    assert_eq!(doc.layers.len(), layers);
}
