// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! Ask once before a document loads linked files from outside its own folder. A received file can
//! name any local path, and showing that file's pixels (or saving them into the document) would
//! pass them on. Until the user agrees, such links are not followed
//! ([`lantern_photo_engine::doc_path::ask_before_external_links`]); the layers keep their last rendering.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::path::Path;

use lantern::behavior::IconId;
use lantern::ui::dialog::{PromptAnswer, PromptChoice, StandardPrompt};
use serde_json::json;

use super::alerts;
use crate::LanternPhotoApp;

/// What the prompt asked about: the document whose links wait for the answer.
pub(crate) struct ExternalLinks {
    document: String,
}

const QUESTION: &str = "This document links to files outside its own folder. Load them?";
const SHOWN: usize = 3;

/// The stored paths of `links` that point outside the folder of `document`, when the app asks and the
/// user has not agreed for this document yet.
pub(crate) fn outside_links(links: &[(String, Vec<u64>)], document: &str, ask: bool, approved: bool) -> Vec<String> {
    if !ask || approved {
        return Vec::new();
    }
    lantern_photo_engine::doc_path::external_links(links.iter().map(|(path, _)| path.as_str()), Path::new(document))
}

/// The prompt's text: the question and the first few files.
pub(crate) fn message(outside: &[String]) -> String {
    let mut text = format!("{}\n", tl!(QUESTION));
    for path in outside.iter().take(SHOWN) {
        text.push('\n');
        text.push_str(path);
    }
    if outside.len() > SHOWN {
        text.push_str(&format!("\n… +{}", outside.len() - SHOWN));
    }
    text
}

/// Opens the question for the active document the first time its links point outside its folder.
/// Called every frame the active document has linked files; it asks once per document and session.
pub(crate) fn ask(app: &mut LanternPhotoApp, ctx: &egui::Context) {
    if !lantern_photo_engine::doc_path::asks_before_external_links() {
        return;
    }
    let Some(state) = app.session.active() else { return };
    let Some(document) = state.path.clone() else { return };
    let asked_id = egui::Id::new("lantern-photo-external-links-asked");
    let asked: Vec<String> = ctx.data(|d| d.get_temp(asked_id)).unwrap_or_default();
    if asked.contains(&document) {
        return;
    }
    let links = lantern_photo_engine::link_watch::linked_files(&state.doc);
    let outside = outside_links(&links, &document, true, lantern_photo_engine::doc_path::approved(Path::new(&document)));
    if outside.is_empty() {
        return;
    }
    let prompt = StandardPrompt::custom(message(&outside))
        .title(tl!("Linked Files"))
        .icon(IconId::new("warning"))
        .button(PromptChoice::Proceed, tl!("Load Links"))
        .button(PromptChoice::Cancel, tl!("Don't Load"))
        .tag(ExternalLinks { document: document.clone() });
    if alerts::open_prompt(app, prompt).is_ok() {
        let mut asked = asked;
        asked.push(document);
        ctx.data_mut(|d| d.insert_temp(asked_id, asked));
    }
}

/// The `PROMPTS` entry: Load Links approves the document's outside links and refreshes the linked
/// layers; Don't Load leaves them as they were. `false` for another family's answer.
pub(crate) fn answer(app: &mut LanternPhotoApp, _ctx: &egui::Context, answer: &mut PromptAnswer) -> bool {
    let Some(asked) = answer.take_tag::<ExternalLinks>() else { return false };
    if answer.choice == PromptChoice::Proceed {
        lantern_photo_engine::doc_path::approve_external_links(Path::new(&asked.document));
        if app.session.active().and_then(|state| state.path.as_deref()) == Some(asked.document.as_str())
            && let Err(error) = app.run("layer.smartObjects.updateChanged", json!({}))
        {
            alerts::report_error(app, error);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(paths: &[&str]) -> Vec<(String, Vec<u64>)> {
        paths.iter().map(|path| (path.to_string(), vec![1])).collect()
    }

    #[test]
    fn only_links_outside_the_documents_folder_are_asked_about() {
        let folder = std::env::temp_dir().join("lantern-photo-links-prompt");
        let document = folder.join("art.lphoto").to_string_lossy().into_owned();
        let elsewhere = std::env::temp_dir().join("lantern-photo-links-prompt-elsewhere").join("x.png").to_string_lossy().into_owned();
        let all = links(&["logo.png", &elsewhere]);
        assert_eq!(outside_links(&all, &document, true, false), [elsewhere.clone()]);
        assert!(outside_links(&all, &document, false, false).is_empty(), "the app is not asking");
        assert!(outside_links(&all, &document, true, true).is_empty(), "already approved");
        assert!(outside_links(&links(&["logo.png"]), &document, true, false).is_empty(), "a link beside the document");
    }

    #[test]
    fn the_prompt_lists_the_first_files_and_counts_the_rest() {
        let many: Vec<String> = (0..5).map(|n| format!("/a/{n}.png")).collect();
        let text = message(&many);
        assert!(text.contains("/a/0.png") && text.contains("/a/2.png") && !text.contains("/a/3.png"), "{text}");
        assert!(text.ends_with("… +2"), "{text}");
    }
}
