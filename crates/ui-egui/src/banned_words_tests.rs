// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.

const BANNED_WORDS: [&str; 3] = ["photoshop", "illustrator", "adobe"];

fn contains_banned_word(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    BANNED_WORDS.into_iter().find(|word| lower.contains(word))
}

#[test]
fn menu_catalog_has_no_banned_product_names_and_keeps_command_ids() {
    for (path, label, _, id) in crate::menu_catalog::CATALOG {
        for segment in *path {
            assert!(
                contains_banned_word(segment).is_none(),
                "menu path segment `{segment}` for `{id}` contains a banned product name"
            );
        }
        assert!(
            contains_banned_word(label).is_none(),
            "menu label `{label}` for `{id}` contains a banned product name"
        );
    }
    assert!(
        crate::menu_catalog::CATALOG
            .iter()
            .any(|(_, label, _, id)| *id == "file.export.pathsToIllustrator" && *label == "Paths to Vector File…"),
        "Paths to Vector File menu entry must keep its command id"
    );
}

#[test]
fn ui_strings_in_updated_sites_have_no_banned_product_names() {
    // Check `tl!("...")` calls across the updated UI files.
    let tl_files: &[(&str, &str)] = &[
        ("ui/dialogs/file_forms.rs", include_str!("dialogs/file_forms.rs")),
        ("ui/smart_svg_ui.rs", include_str!("smart_svg_ui.rs")),
        ("ui/dialogs/open_prompt.rs", include_str!("dialogs/open_prompt.rs")),
        ("ui/dialogs/smart_filter_dialog.rs", include_str!("dialogs/smart_filter_dialog.rs")),
        ("ui/panels/actions/files.rs", include_str!("panels/actions/files.rs")),
        ("ui/panels/actions/host.rs", include_str!("panels/actions/host.rs")),
        ("ui/prefs/prefs_ui/shortcuts.rs", include_str!("prefs/prefs_ui/shortcuts.rs")),
    ];
    for (file, source) in tl_files {
        let mut rest = *source;
        while let Some((_, after)) = rest.split_once("tl!(\"") {
            let Some((literal, next)) = after.split_once('"') else { break };
            assert!(
                contains_banned_word(literal).is_none(),
                "{file}: `tl!(\"{literal}\")` contains a banned product name"
            );
            rest = next;
        }
    }

    // Check the specific UI strings fixed in U-05 and U-06 that are not `tl!(\"...\")` literals.
    let invoke = include_str!("menus/invoke.rs");
    assert!(invoke.contains("tl!(\"Choose a format that keeps it, such as PSD, or save a copy.\")"));
    assert!(!invoke.to_ascii_lowercase().contains("such as photoshop"));

    let smart_svg = include_str!("smart_svg_ui.rs");
    assert!(smart_svg.contains("(Editor::Illustrator, \"illustrator\", \"External vector editor\")"));

    let actions_files = include_str!("panels/actions/files.rs");
    assert!(actions_files.contains("{n} step with no action-file (.atn) equivalent left out"));
    assert!(actions_files.contains("{n} steps with no action-file (.atn) equivalent left out"));

    let shortcuts = include_str!("prefs/prefs_ui/shortcuts.rs");
    assert!(shortcuts.contains("Format::new(KYS_FORMAT, \"Keyboard Shortcuts (.kys)\""));
}
