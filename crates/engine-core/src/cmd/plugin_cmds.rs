// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! `plugin.*` commands: sandboxed WebAssembly filter plug-ins (`lantern-photo-plugins`).
//!
//! Plug-ins are installed per process (`plugin.install`, or the Plug-ins preference folder),
//! listed with `plugin.list` and run with `plugin.run` on the active pixel layer, a targeted
//! channel, or a smart object (recorded as a smart filter, re-run on re-render while the plug-in
//! is installed). Runs respect the selection and are one undo step.

use std::sync::Mutex;

use lantern_photo_doc::{LayerContent, SmartFilter};
use lantern_photo_plugins::{Plugin, registry};
use lantern_photo_raster::{Interrupt, Surface};
use serde_json::{Map, Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

/// The smart-filter command id plug-in runs are recorded under.
pub const RUN: &str = "plugin.run";

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn err(e: lantern_photo_plugins::Error) -> EngineError {
    match e {
        lantern_photo_plugins::Error::Cancelled => EngineError::Cancelled,
        other => EngineError::Other(other.to_string()),
    }
}

fn always(_: &Session) -> std::result::Result<(), String> {
    Ok(())
}

/// JSON description of an installed plug-in.
pub fn describe(p: &Plugin) -> Value {
    let m = p.manifest();
    json!({
        "id": m.id, "name": m.name, "version": m.version, "kind": m.kind, "author": m.author, "description": m.description,
        "params": m.params_notation(), "paramsSchema": serde_json::to_value(m).ok().and_then(|v| v.get("params").cloned()),
        "overlap": m.overlap, "area": m.area, "size": p.size(), "source": p.source(),
    })
}

/// The plug-in's own parameters from command params: `params` if given, else the top-level keys
/// minus the ones the command itself uses.
fn plugin_params(p: &Value) -> Value {
    if let Some(v) = p.get("params") {
        return v.clone();
    }
    match p {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| !command_key(k)).map(|(k, v)| (k.clone(), v.clone())).collect()),
        _ => Value::Object(Map::new()),
    }
}

/// A top-level `plugin.run` key the command itself uses (or a dialog's private `__` key), not a
/// plug-in parameter.
fn command_key(k: &str) -> bool {
    matches!(k, "id" | "layer" | "target" | "channel") || k.starts_with("__")
}

/// Proxy factor for a live preview of `plugin.run` with `p` on a document reduced `k` times: the
/// plug-in's [`lantern_photo_plugins::Manifest::preview_factor`] (its `"unit": "px"` parameters set
/// the limit, not the built-in filters' parameter names). `k` when the plug-in isn't installed.
pub fn preview_factor(p: &Value, k: u32) -> u32 {
    let Ok(plugin) = plugin_by_id(RUN, p) else { return k };
    match plugin_params(p) {
        Value::Object(params) => plugin.manifest().preview_factor(&params, k),
        // `null` means the defaults (see `Manifest::resolve_params`).
        Value::Null => plugin.manifest().preview_factor(&Map::new(), k),
        _ => k,
    }
}

/// Rewrites `plugin.run` params `p` for a live preview on a copy of the document reduced `k`
/// times: the plug-in's pixel-sized parameters (`"unit": "px"`, under `params` or at the top
/// level, as [`plugin_params`] reads them) are divided by `k`, so the preview shows the lengths OK
/// applies (#7524). Nothing changes when the plug-in isn't installed (the run then fails as usual)
/// or for values of the wrong type (the run rejects them).
pub fn scale_for_preview(p: &mut Value, k: u32) {
    if k <= 1 {
        return;
    }
    let Ok(plugin) = plugin_by_id(RUN, p) else { return };
    let nested = p.get("params").is_some();
    let mut params = match plugin_params(p) {
        Value::Object(params) => params,
        Value::Null => Map::new(),
        _ => return,
    };
    plugin.manifest().scale_for_preview(&mut params, k);
    let Value::Object(o) = p else { return };
    if nested {
        o.insert("params".into(), Value::Object(params));
    } else {
        // Top-level form: write back only plug-in keys, never the command's own (`id`, `channel`…).
        o.extend(params.into_iter().filter(|(key, _)| !command_key(key)));
    }
}

fn plugin_by_id(cmd: &str, p: &Value) -> Result<std::sync::Arc<Plugin>> {
    let id = p.get("id").and_then(Value::as_str).ok_or_else(|| bad(cmd, "missing `id` (see plugin.list)"))?;
    registry::get(id).ok_or_else(|| err(lantern_photo_plugins::Error::NotFound(id.into())))
}

pub(crate) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let plugin = plugin_by_id(RUN, p)?;
    let params = plugin_params(p);
    // Bad parameters fail before anything is touched.
    let resolved = Value::Object(plugin.manifest().resolve_params(&params).map_err(|e| bad(RUN, e.to_string()))?);
    let layer = crate::commands::layer_param(s, p)?;
    let label = plugin.manifest().name.clone();
    let id = plugin.id().to_string();
    let p = p.clone();
    let result_id = id.clone();
    let message = label.clone();
    crate::jobs::edit_job(
        s,
        &label,
        move |doc, _, ctx| {
            ctx.check()?;
            let selection = doc.selection.clone();
            let canvas = doc.bounds();
            let apply =
                |surface: &Surface| ctx.stage(0.0, 1.0, &message, |ctl| plugin.apply_with(surface, canvas, selection.as_ref(), &resolved, ctl)).map_err(err);
            if let Some(surf) = crate::channel_cmds::channel_surface_for_filter(doc, Some(layer), &p)? {
                *surf = apply(surf)?;
                return Ok(());
            }
            crate::commands::check_pixels_unlocked(doc, layer)?;
            let keep_alpha = doc.effective_locks(layer).transparency;
            let l = doc.layer_mut(layer).ok_or(EngineError::NoLayer(layer))?;
            match &mut l.content {
                LayerContent::Raster(surf) => {
                    // Lock Transparency: the plug-in may change colour but not alpha (as built-in filters).
                    let before = keep_alpha.then(|| surf.clone());
                    *surf = apply(surf)?;
                    if let Some(before) = &before {
                        crate::filters::keep_alpha(before, surf, &|| ctx.cancelled())?;
                    }
                    Ok(())
                }
                LayerContent::Smart(_) => {
                    let sf = SmartFilter {
                        command: RUN.into(),
                        params: json!({"id": id, "params": resolved}),
                        blend: lantern_photo_color::BlendMode::Normal,
                        opacity: 1.0,
                        visible: true,
                    };
                    crate::smart_cmds::add_smart_filter_in(doc, layer, sf, selection.as_ref(), ctx)
                }
                other => {
                    Err(EngineError::Other(format!("plug-in filters need a pixel layer (active layer is {} {} layer)", other.article(), other.kind_name())))
                }
            }
        },
        move |()| json!({"layer": layer.0, "plugin": result_id}),
    )
}

/// Smart-filter re-render of a recorded `plugin.run` (see `filters::apply_filter_to_surface`).
/// Skip missing or failed stored plug-ins as before, but propagate job cancellation.
pub(crate) fn apply_to_surface(
    params: &Value,
    surf: &Surface,
    selection: Option<&Surface>,
    canvas: lantern_photo_geom::Rect,
    ctx: &crate::jobs::JobCtx,
) -> Result<Option<Surface>> {
    let Some(plugin) = params.get("id").and_then(Value::as_str).and_then(registry::get) else {
        return Ok(None);
    };
    let cancelled = || ctx.cancelled();
    let ctl = Interrupt::cancel_only(&cancelled);
    match plugin.apply_with(surf, canvas, selection, params.get("params").unwrap_or(&Value::Null), &ctl) {
        Ok(out) => Ok(Some(out)),
        Err(lantern_photo_plugins::Error::Cancelled) => Err(EngineError::Cancelled),
        Err(_) => Ok(None),
    }
}

/// Largest base64 payload `plugin.install` accepts (the module limit, encoded).
const MAX_DATA_CHARS: usize = (32 << 20) / 3 * 4 + 4;

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    // plugin.install historically accepts both alphabet variants, including mixed input.
    // Keep that input policy while the library validates padding and decodes the bytes.
    lantern_photo_paint::tile::b64_decode(&s.replace('-', "+").replace('_', "/"))
}

fn install(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "plugin.install";
    let plugin = if let Some(data) = p.get("data") {
        let data = data.as_str().ok_or_else(|| bad(CMD, "`data` must be a base64 string"))?;
        if data.len() > MAX_DATA_CHARS {
            return Err(bad(CMD, "`data` is larger than the module limit"));
        }
        let bytes = b64_decode(data).ok_or_else(|| bad(CMD, "`data` is not valid base64"))?;
        Plugin::load(&bytes, lantern_photo_plugins::Limits::default()).map_err(err)?
    } else if let Some(path) = p.get("path") {
        let path = path.as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad(CMD, "`path` must be a file path"))?;
        load_path(path)?
    } else {
        return Err(bad(CMD, "give `path` (a .wasm file) or `data` (the module as base64)"));
    };
    let replace = p.get("replace").and_then(Value::as_bool).unwrap_or(true);
    if !replace && registry::get(plugin.id()).is_some() {
        return Err(bad(CMD, format!("a plug-in with id {:?} is already installed", plugin.id())));
    }
    Ok(describe(&registry::install(plugin)))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_path(path: &str) -> Result<Plugin> {
    registry::load_file(std::path::Path::new(path), lantern_photo_plugins::Limits::default()).map_err(err)
}

#[cfg(target_arch = "wasm32")]
fn load_path(_: &str) -> Result<Plugin> {
    Err(EngineError::message(
        "error.core.plugin_cmds.installing_from_a_path_is_not_available_on_the",
        "installing from a path is not available on the web; pass the module as base64 `data`",
    ))
}

/// The plug-in folder last loaded from the preferences, and what happened.
static FOLDER: Mutex<Option<(String, Value)>> = Mutex::new(None);

/// Loads the Plug-ins preference folder (`*.wasm`) when it is enabled and has changed since the
/// last load. Called whenever preferences are applied (startup, `prefs.set`). Native only.
pub(crate) fn sync_prefs(s: &Session) {
    let pi = &s.prefs().plug_ins;
    let folder = pi.additional_plugins_folder.trim();
    if !pi.use_additional_plugins_folder || folder.is_empty() {
        return;
    }
    let mut last = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref().is_some_and(|(f, _)| f == folder) {
        return;
    }
    *last = Some((folder.to_string(), load_folder(folder)));
}

#[cfg(not(target_arch = "wasm32"))]
fn load_folder(folder: &str) -> Value {
    match registry::load_folder(std::path::Path::new(folder)) {
        Ok(r) => json!({"folder": folder, "loaded": r.loaded, "failed": r.failed.iter().map(|(f, e)| json!({"file": f, "error": e})).collect::<Vec<_>>()}),
        Err(e) => json!({"folder": folder, "error": e.to_string()}),
    }
}

#[cfg(target_arch = "wasm32")]
fn load_folder(folder: &str) -> Value {
    json!({"folder": folder, "error": "plug-in folders are not available on the web"})
}

fn reload(s: &mut Session, p: &Value) -> Result<Value> {
    let folder = match p.get("path") {
        Some(v) => v.as_str().filter(|f| !f.trim().is_empty()).ok_or_else(|| bad("plugin.reload", "`path` must be a folder"))?.trim().to_string(),
        None => s.prefs().plug_ins.additional_plugins_folder.trim().to_string(),
    };
    if folder.is_empty() {
        return Err(bad("plugin.reload", "no folder: pass `path` or set Preferences › Plug-ins › Additional Plug-ins Folder"));
    }
    let report = load_folder(&folder);
    if let Some(e) = report.get("error").and_then(Value::as_str) {
        return Err(EngineError::Other(e.to_string()));
    }
    *FOLDER.lock().unwrap_or_else(|e| e.into_inner()) = Some((folder, report.clone()));
    Ok(report)
}

/// The plug-in command specs.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "plugin.list",
            label: "List Plug-ins",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |_, _| {
                let folder = FOLDER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, r)| r.clone());
                Ok(json!({"plugins": registry::list().iter().map(|p| describe(p)).collect::<Vec<_>>(), "folder": folder}))
            },
            journal: false,
        },
        CommandSpec {
            id: "plugin.install",
            label: "Install Plug-in…",
            menu: &["Filter", "Plug-ins"],
            shortcut: None,
            params: r##"{"path":text,"data":json,"replace":bool=true} (path: a .wasm file, native only; data: the module as base64)"##,
            enabled: always,
            run: install,
            journal: false,
        },
        CommandSpec {
            id: "plugin.remove",
            label: "Remove Plug-in",
            menu: &[],
            shortcut: None,
            params: r##"{"id":text}"##,
            enabled: always,
            run: |_, p| {
                let id = p.get("id").and_then(Value::as_str).ok_or_else(|| bad("plugin.remove", "missing `id`"))?;
                if registry::remove(id) { Ok(json!({"removed": id})) } else { Err(err(lantern_photo_plugins::Error::NotFound(id.into()))) }
            },
            journal: false,
        },
        CommandSpec {
            id: "plugin.reload",
            label: "Reload Plug-ins",
            menu: &[],
            shortcut: None,
            params: r##"{"path":text} (a folder of .wasm plug-ins; default: the Plug-ins preference folder)"##,
            enabled: always,
            run: reload,
            journal: false,
        },
        CommandSpec {
            id: RUN,
            label: "Run Plug-in",
            menu: &[],
            shortcut: None,
            params: r##"{"id":text,"params":json} (plug-in parameters under "params" or at the top level; see plugin.list)"##,
            enabled: crate::filters::has_filterable_layer,
            run,
            journal: true,
        },
    ]
}

#[cfg(test)]
#[path = "plugin_cmds/tests.rs"]
mod tests;
