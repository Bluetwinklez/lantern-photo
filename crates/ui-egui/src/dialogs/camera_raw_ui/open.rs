// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
use super::convert::{RawProxy, RawStart, apply_raw_conversions, open_pixels, open_raw_pixels, output_sharpening, raw_conversions};
use super::sidecar::{read_configured_sidecar, write_sidecar};
use super::{CameraRaw, LayerId, LanternPhotoApp, Rect, Value, json};
use lantern_photo_engine::color_cmds::ColorExt;

/// Opens the dialog on the active layer.
/// Where OK writes: a new filter on the layer, or an existing smart filter (by index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    NewFilter,
    SmartFilter(usize),
    /// The open-time dialog of a raw file just opened (File › Open): OK is **Open**, Cancel
    /// closes the document again. See [`RawOpen`].
    OpenRaw,
}

/// A raw file opened interactively, shown in Camera Raw before it is kept (as Photoshop opens
/// raws in Adobe Camera Raw first). The document is already developed with the defaults; Open
/// re-develops it when Temperature, Tint, Exposure, Shadows, Highlights, Clarity, Texture,
/// Dehaze or the demosaic method changed, or the sidecar has a crop (those act on the sensor
/// data, see [`lantern_photo_io::raw::import_raw_tuned`]) and applies the other settings as one
/// Camera Raw step, then marks the document unmodified. Cancel closes it.
#[derive(Clone, Debug)]
pub struct RawOpen {
    pub document: lantern_photo_doc::DocId,
    pub name: String,
    pub path: Option<String>,
    /// The file, when it was opened from bytes (no path to read it again from).
    pub bytes: Option<std::sync::Arc<Vec<u8>>>,
    /// The demosaic method the open developed it with.
    pub developed_with: lantern_photo_io::raw::Demosaic,
    /// The method chosen in the dialog: Open re-develops when it differs from `developed_with`.
    pub demosaic: lantern_photo_io::raw::Demosaic,
    /// The file decoded once for the dialog's preview and for Open's re-develop (the sensor data
    /// is 2 bytes per pixel): freed with the last copy of this, when the dialog closes.
    pub decoded: Option<std::sync::Arc<lantern_photo_io::raw::RawDecode>>,
    /// The crop of the file's sidecar (in the raw's stored orientation): Open re-develops and
    /// crops to it. The settings have no crop, so the dialog previews the whole frame.
    pub crop: Option<lantern_photo_io::camera_raw_xmp::Crop>,
    /// The rating and label: its sidecar's, then the dialog's when it finishes. A sidecar written
    /// for it keeps them.
    pub marks: lantern_photo_io::camera_raw_xmp::Marks,
    /// Marked for deletion in the dialog: Done moves the file to the system's trash.
    pub trash: bool,
}

/// Should an interactive open of `name` show the open-time Camera Raw dialog? `warnings` are
/// the import's: only a raw developed from its sensor data qualifies (not a preview fallback).
pub fn wants_open_dialog(app: &LanternPhotoApp, warnings: &[String]) -> bool {
    app.session.prefs().raw_defaults.open_in_camera_raw && warnings.iter().any(|w| w.contains(lantern_photo_io::raw::DEVELOPED_NOTE))
}

/// `warnings` without the "developed with default settings" note: the open-time dialog shows
/// how the raw is developed.
pub fn without_develop_note(warnings: &[String]) -> Vec<String> {
    warnings.iter().filter(|w| !w.contains(lantern_photo_io::raw::DEVELOPED_NOTE)).cloned().collect()
}

/// Queues the open-time dialog for the document whose import completed, independent of the
/// active tab: the dialog shows on the next frame, or adds it to its filmstrip when it is already
/// open. A delayed completion for a closed document must not review another photograph.
/// `warnings` are the import's: its note says which demosaic method the open developed with.
pub fn queue_open_dialog(
    app: &mut LanternPhotoApp,
    document: lantern_photo_doc::DocId,
    name: &str,
    path: Option<&str>,
    bytes: Option<&std::sync::Arc<Vec<u8>>>,
    warnings: &[String],
) -> Result<(), String> {
    if app.raw_shelf.iter().any(|h| h.raw.document == document) {
        return Ok(());
    }
    let st = app.session.document_mut(document).ok_or("the imported raw document is missing")?;
    let decoded = st.raw_open_decode.take().filter(|(revision, _)| *revision == st.revision).map(|(_, decode)| decode);
    // The method the open actually used (`jobs::import_options` at the job's start), from its
    // note: the preference may have changed while a background open ran.
    let method = lantern_photo_io::raw::developed_demosaic(warnings).unwrap_or_else(|| app.session.prefs().raw_defaults.demosaic.method());
    // Read now: a filmstrip raw that is never shown still opens with its sidecar's crop, and its tile shows the
    // sidecar's rating and label.
    let report = path.and_then(|path| read_configured_sidecar(app, path)).map(|(_, report, _)| report).unwrap_or_default();
    let raw = RawOpen {
        document,
        name: name.to_string(),
        path: path.map(str::to_string),
        bytes: bytes.cloned(),
        developed_with: method,
        demosaic: method,
        decoded,
        crop: report.crop,
        marks: report.marks,
        trash: false,
    };
    let retain_decode = raw.decoded.is_some();
    let held = super::filmstrip::HeldRaw::new(app, raw);
    app.raw_shelf.push(held);
    if retain_decode {
        super::filmstrip::retain_decode(app, document);
    }
    Ok(())
}

/// Opens the open-time dialog on a queued raw's (only) layer.
#[cfg(test)]
pub(super) fn open_raw(app: &mut LanternPhotoApp, ctx: &egui::Context, mut raw: RawOpen) -> Result<(), String> {
    attach_decode(&mut raw);
    open_raw_with(app, ctx, raw, None, None)
}

/// [`open_raw`], or with `kept` settings and the settings they started from (a filmstrip raw
/// shown again).
pub(super) fn open_raw_with(
    app: &mut LanternPhotoApp,
    ctx: &egui::Context,
    mut raw: RawOpen,
    kept: Option<(CameraRaw, CameraRaw)>,
    preview: Option<RawProxy>,
) -> Result<(), String> {
    // A filmstrip entry may have captured its crop before the user changed this preference.
    // Recheck at display time so an ignored sidecar cannot affect the eventual open.
    if app.session.prefs().raw_defaults.ignore_xmp_sidecars {
        raw.crop = None;
        raw.marks = Default::default();
    }
    let index = document_index(app, raw.document).ok_or("the raw document was closed")?;
    app.session.set_active(index);
    let (layer, surf, _) = crate::distort_ui::active_pixels(app)?;
    if let Some((params, original)) = kept {
        return open_raw_pixels(app, ctx, layer, surf, params, RawStart { raw, preview, original: Some(original), auto_tone: false });
    }
    // The file's sidecar (`IMG_0001.xmp` beside it) fills the dialog, as Camera Raw's does; the
    // status bar names what it could not apply.
    let mut params = CameraRaw::default();
    let mut from_sidecar = false;
    if let Some((loaded, report, file)) = raw.path.as_deref().and_then(|path| read_configured_sidecar(app, path)) {
        params = loaded;
        raw.crop = report.crop;
        raw.marks = report.marks.clone();
        from_sidecar = true;
        app.ui.status = if report.ignored.is_empty() {
            crate::i18n::fmt(tl!("Settings from {name}"), &[("name", &file)])
        } else {
            crate::i18n::fmt(
                tl!("Settings from {name}; {count} not supported: {names}"),
                &[("name", &file), ("count", &report.ignored.len().to_string()), ("names", &report.ignored.join(", "))],
            )
        };
        app.ui.status_error = false;
    }
    // Camera Raw Defaults › Apply auto tone: a file without its own settings opens with Auto.
    let auto_tone = !from_sidecar && app.session.prefs().raw_defaults.apply_auto_tone;
    open_raw_pixels(app, ctx, layer, surf, params, RawStart { raw, preview, original: None, auto_tone })
}

/// Gives `raw` the decode (the open's kept one, else one made now) the dialog's preview curve and Open's re-develop
/// share, so the file is decoded once. A raw that already holds its decode, or whose file is gone, is left as it is.
pub(super) fn attach_decode(raw: &mut RawOpen) {
    if raw.decoded.is_none() {
        raw.decoded = decode_source(raw.bytes.as_deref().map(Vec::as_slice), raw.path.as_deref(), || false);
    }
}

fn decode_source(bytes: Option<&[u8]>, _path: Option<&str>, cancelled: impl Fn() -> bool) -> Option<std::sync::Arc<lantern_photo_io::raw::RawDecode>> {
    if cancelled() {
        return None;
    }
    let file: std::borrow::Cow<'_, [u8]> = match bytes {
        Some(bytes) => std::borrow::Cow::Borrowed(bytes),
        #[cfg(not(target_arch = "wasm32"))]
        None => std::borrow::Cow::Owned(read_raw_file(_path?, &cancelled).ok()?),
        #[cfg(target_arch = "wasm32")]
        None => return None,
    };
    if cancelled() {
        return None;
    }
    lantern_photo_io::raw::take_kept_decode(&file).or_else(|| lantern_photo_io::raw::RawDecode::new(&file).ok().map(std::sync::Arc::new))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const DECODE_JOB: &str = "photo.cameraRaw.decode";

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct DecodeRequest {
    job: lantern_photo_engine::jobs::JobId,
    document: lantern_photo_doc::DocId,
    revision: u64,
    snapshot: std::sync::Weak<lantern_photo_doc::Document>,
    layer: LayerId,
    prepared: std::sync::mpsc::Receiver<PreparedRaw>,
}

#[cfg(not(target_arch = "wasm32"))]
struct PreparedRaw {
    decoded: Option<std::sync::Arc<lantern_photo_io::raw::RawDecode>>,
    preview: RawProxy,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cancel_decode(app: &mut LanternPhotoApp) {
    if let Some(pending) = app.raw_decode_job.take() {
        app.session.cancel_job(pending.job);
    }
}

/// Keep the previous filmstrip entry visible while the selected entry's preview is prepared.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn start_decode(app: &mut LanternPhotoApp, raw: &RawOpen, attempted: bool) -> Result<bool, String> {
    use lantern_photo_engine::{EngineError, jobs::Started};

    if !app.background_jobs || app.session.cooperative_jobs() {
        cancel_decode(app);
        return Ok(false);
    }

    let document = raw.document;
    let index = document_index(app, document).ok_or("the raw document was closed")?;
    let state = &app.session.documents()[index];
    let revision = state.revision;
    let snapshot = std::sync::Arc::downgrade(&state.doc);
    let canvas = state.doc.bounds();
    if app.raw_decode_job.as_ref().is_some_and(|p| {
        p.document == document && p.revision == revision && p.snapshot.ptr_eq(&snapshot) && Some(p.layer) == state.active_layer
    }) {
        return Ok(true);
    }
    let pixels = crate::distort_ui::document_pixels(state);
    cancel_decode(app);
    let (layer, surface, _) = pixels?;
    let (bytes, path) = (raw.bytes.clone(), raw.path.clone());
    let decoded = raw.decoded.clone();
    let label = crate::i18n::fmt(tl!("Preparing RAW Develop for {name}"), &[("name", &raw.name)]);
    let apply_snapshot = snapshot.clone();
    let (send, prepared) = std::sync::mpsc::channel();
    let lane = app.raw_prepare_lane.clone();
    let started = app.session.start_job(
        DECODE_JOB,
        json!({"docId": document.0}),
        &label,
        false,
        move |job| {
            job.check()?;
            // The codec may finish its current call after cancellation. Limit heavy work to one entry.
            let _slot = lane.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            job.check()?;
            let decoded = if decoded.is_none() && !attempted {
                job.progress(0.05, "Reading and decoding RAW");
                decode_source(bytes.as_deref().map(Vec::as_slice), path.as_deref(), || job.cancelled())
            } else {
                decoded
            };
            job.check()?;
            job.progress(0.65, "Preparing RAW Develop preview");
            let preview = RawProxy::build(canvas, &surface).map_err(EngineError::Other)?;
            job.check()?;
            job.progress(1.0, "Preparing RAW Develop preview");
            Ok(PreparedRaw { decoded, preview })
        },
        move |session, result| {
            if session.documents().iter().any(|st| {
                st.doc.id == document && st.active_layer == Some(layer) && st.revision == revision && apply_snapshot.ptr_eq(&std::sync::Arc::downgrade(&st.doc))
            }) {
                let _ = send.send(result);
            }
            Ok(Value::Null)
        },
    ).map_err(|e| e.to_string())?;
    match started {
        Started::Job(job) => {
            app.raw_decode_job = Some(DecodeRequest { job, document, revision, snapshot, layer, prepared });
            Ok(true)
        }
        Started::Done(_) => Ok(false),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn on_decode_event(app: &mut LanternPhotoApp, event: &lantern_photo_engine::jobs::JobEvent) -> bool {
    use lantern_photo_engine::jobs::JobOutcome;

    if event.command != DECODE_JOB {
        return false;
    }
    if !app.raw_decode_job.as_ref().is_some_and(|p| p.job == event.id) {
        return true;
    }
    let Some(pending) = app.raw_decode_job.take() else { return true };
    let Some(i) = app.raw_shelf.iter().position(|held| held.raw.document == pending.document) else { return true };
    if !app.session.documents().iter().any(|st| {
        st.doc.id == pending.document && st.active_layer == Some(pending.layer) && st.revision == pending.revision
            && pending.snapshot.ptr_eq(&std::sync::Arc::downgrade(&st.doc))
    }) {
        return true;
    }
    if !matches!(event.outcome, JobOutcome::Done(_)) {
        if app.raw.is_none() {
            app.raw_shelf.remove(i);
        }
        if let JobOutcome::Failed(error) = &event.outcome {
            crate::notices::error(app, error.clone());
        }
        return true;
    }
    let Ok(PreparedRaw { decoded, preview }) = pending.prepared.try_recv() else { return true };
    app.raw_shelf[i].decode_attempted = true;
    app.raw_shelf[i].raw.decoded = decoded;
    // A Camera Raw filter can have opened while the first filmstrip entry was preparing.
    if app.raw.as_ref().is_some_and(|shown| shown.target != Target::OpenRaw) {
        super::filmstrip::retain_decode(app, pending.document);
        return true;
    }
    let ctx = app.ctx().clone();
    if let Err(error) = super::filmstrip::open_prepared(app, &ctx, i, Some(preview)) {
        if app.raw.is_none() {
            app.raw_shelf.remove(i);
        }
        crate::notices::error(app, error);
    }
    true
}

pub(super) fn document_index(app: &LanternPhotoApp, id: lantern_photo_doc::DocId) -> Option<usize> {
    app.session.documents().iter().position(|st| st.doc.id == id)
}

/// The non-default settings of `p` as engine params.
pub(super) fn non_defaults(p: &CameraRaw) -> Value {
    let full = serde_json::to_value(p).unwrap_or(json!({}));
    let def = serde_json::to_value(CameraRaw::default()).unwrap_or(json!({}));
    let mut out = serde_json::Map::new();
    if let (Value::Object(f), Value::Object(d)) = (full, def) {
        for (k, v) in f {
            if d.get(&k) != Some(&v) {
                out.insert(k, v);
            }
        }
    }
    Value::Object(out)
}

/// The job id of an open-time re-develop (not an engine command: the shell starts it).
pub const REDEVELOP_JOB: &str = "cameraRaw.redevelop";

/// An open-time re-develop running in the background: what to finish with when it lands.
#[derive(Clone, Debug)]
pub struct Redevelop {
    pub job: lantern_photo_engine::jobs::JobId,
    params: CameraRaw,
    raw: RawOpen,
    /// The job is the final Camera Raw step (`filter.cameraRaw`), not the re-develop: when it
    /// lands the Camera Raw Defaults' conversions follow and the document is marked unmodified.
    filter_step: bool,
    /// The Camera Raw Defaults the open started with, for the conversions after the filter step.
    defaults: lantern_photo_engine::prefs::RawDefaults,
    /// The dialog's Open started this, from these settings: if the re-develop fails, the raw goes
    /// back to the filmstrip to be tried again or cancelled.
    back_to_filmstrip: Option<CameraRaw>,
    /// The raw was the one the dialog showed at Open: once the re-develop lands, its settings are
    /// the ones Apply Previous Settings gives.
    remember: bool,
}

/// The sliders a raw open applies while developing, before the tone curve (as Camera Raw does).
pub(super) fn raw_stage(p: &CameraRaw) -> lantern_photo_io::raw::Tone {
    lantern_photo_io::raw::Tone { shadows: p.shadows, highlights: p.highlights, clarity: p.clarity, texture: p.texture, dehaze: p.dehaze }
}

/// Open: re-develop for raw-stage settings, apply the rest, keep the document unmodified.
///
/// Re-developing reads and decodes the whole raw again, so in the desktop app (background jobs
/// on) it runs as a job like the open itself: the reply is `{"job", "pending": true}`, the
/// document is locked meanwhile, and [`on_redevelop_event`] finishes when it lands. Elsewhere
/// (tests, the web) it runs inline.
pub(super) fn commit_open_raw(app: &mut LanternPhotoApp, params: &CameraRaw, raw: &RawOpen, loaded: Option<&CameraRaw>) -> Result<Value, String> {
    let index = document_index(app, raw.document).ok_or("the raw document was closed")?;
    write_sidecar(app, raw, params, loaded);
    // `open_all` can commit never-shown filmstrip raws whose crop was captured before Ignore
    // was selected. Recheck at commit so the preference covers those cached entries too.
    let crop = if app.session.prefs().raw_defaults.ignore_xmp_sidecars { None } else { raw.crop };
    let tuning = lantern_photo_io::raw::RawTuning {
        temperature: params.temperature,
        tint: params.tint,
        exposure: params.exposure,
        demosaic: raw.demosaic,
        shadows: params.shadows,
        highlights: params.highlights,
        clarity: params.clarity,
        texture: params.texture,
        dehaze: params.dehaze,
        // The sidecar's crop: re-developing crops the document, before the Camera Raw step, so
        // the post-crop vignette centres on the crop as in Camera Raw.
        crop,
    };
    // The open itself: the default settings, developed with the method it was opened with.
    let as_opened = lantern_photo_io::raw::RawTuning { demosaic: raw.developed_with, ..Default::default() };
    // Without the file the raw-stage settings stay RGB adjustments, like the filter's.
    let source = match (&raw.bytes, &raw.path) {
        (Some(b), _) => Some(lantern_photo_engine::jobs::OpenSource::Bytes(b.clone())),
        #[cfg(not(target_arch = "wasm32"))]
        (None, Some(p)) => Some(lantern_photo_engine::jobs::OpenSource::Path(p.clone())),
        _ => None,
    };
    let Some(source) = source.filter(|_| tuning != as_opened) else {
        let defaults = app.session.prefs().raw_defaults.clone();
        return finish_open_raw(app, index, params.clone(), None, raw, &defaults);
    };
    app.session.set_active(index);
    let (name, doc_id, decoded) = (raw.name.clone(), raw.document, raw.decoded.clone());
    let work = move |ctx: &lantern_photo_engine::jobs::JobCtx| -> lantern_photo_engine::Result<(lantern_photo_io::ImportResult, bool)> {
        ctx.progress(0.0, "Reading");
        let bytes = match source {
            lantern_photo_engine::jobs::OpenSource::Bytes(b) => b,
            #[cfg(not(target_arch = "wasm32"))]
            lantern_photo_engine::jobs::OpenSource::Path(p) => {
                std::sync::Arc::new(read_raw_file(&p, || ctx.cancelled()).map_err(|e| {
                    if ctx.cancelled() { lantern_photo_engine::EngineError::Cancelled } else { lantern_photo_engine::EngineError::Other(format!("{p}: {e}")) }
                })?)
            }
            #[cfg(target_arch = "wasm32")]
            lantern_photo_engine::jobs::OpenSource::Path(p) => return Err(lantern_photo_engine::EngineError::Other(format!("{p}: cannot read files here"))),
        };
        ctx.check()?;
        ctx.progress(0.05, "Developing");
        match &decoded {
            Some(d) => lantern_photo_io::raw::import_raw_tuned_from(&name, &bytes, &tuning, d),
            None => lantern_photo_io::raw::import_raw_tuned(&name, &bytes, &tuning),
        }
        .map_err(|e| lantern_photo_engine::EngineError::Other(e.to_string()))
    };
    let apply = move |s: &mut lantern_photo_engine::CoreSession, (r, wb): (lantern_photo_io::ImportResult, bool)| replace_raw_document(s, doc_id, r, wb);
    let label = crate::i18n::fmt(tl!("Developing {name}"), &[("name", &raw.name)]);
    let started = if app.background_jobs {
        app.session.start_job(REDEVELOP_JOB, json!({"name": raw.name}), &label, true, work, apply).map_err(|e| e.to_string())?
    } else {
        let v = work(&lantern_photo_engine::jobs::JobCtx::new()).and_then(|t| apply(&mut app.session, t)).map_err(|e| e.to_string())?;
        lantern_photo_engine::jobs::Started::Done(v)
    };
    match started {
        lantern_photo_engine::jobs::Started::Done(v) => {
            let defaults = app.session.prefs().raw_defaults.clone();
            finish_redevelop(app, params, raw, &v, &defaults)
        }
        lantern_photo_engine::jobs::Started::Job(job) => {
            let defaults = app.session.prefs().raw_defaults.clone();
            app.raw_redevelop.push(Redevelop {
                job,
                params: params.clone(),
                raw: raw.clone(),
                filter_step: false,
                defaults,
                back_to_filmstrip: None,
                remember: false,
            });
            app.ui.status = label;
            app.ui.status_error = false;
            Ok(json!({"job": job.0, "pending": true}))
        }
    }
}

/// `reply` is [`commit_open_raw`]'s from the dialog's Open: if it started a background re-develop
/// and that fails, the raw comes back to the filmstrip, its settings having started from `original`.
/// Keeps `params`, the settings of the raw the dialog showed at Open, for Apply Previous Settings
/// once the open `reply` answered has succeeded: at once, or when its background re-develop lands.
pub(super) fn remember_on_success(app: &mut LanternPhotoApp, params: &CameraRaw, reply: &Value) {
    let job = reply.get("job").and_then(Value::as_u64);
    match app.raw_redevelop.iter_mut().find(|r| Some(r.job.0) == job && !r.filter_step) {
        Some(pending) => pending.remember = true,
        None => lantern::imaging::ui::raw_develop::RawDevelopWorkspace::remember_previous(app.ctx(), params),
    }
}

pub(super) fn return_on_failure(app: &mut LanternPhotoApp, reply: &Value, original: &CameraRaw) {
    let job = reply.get("job").and_then(Value::as_u64);
    if let Some(pending) = app.raw_redevelop.iter_mut().find(|r| Some(r.job.0) == job && !r.filter_step) {
        pending.back_to_filmstrip = Some(original.clone());
    }
}

/// Swap the default-developed document `doc_id` for the re-developed one, at the same tab
/// position and with the same path. Returns `{document, docId, previous, warnings, wb}`:
/// `document` is the tab index at apply time, `docId` is the replacement's stable identity.
pub(super) fn replace_raw_document(
    s: &mut lantern_photo_engine::CoreSession,
    doc_id: lantern_photo_doc::DocId,
    mut r: lantern_photo_io::ImportResult,
    wb: bool,
) -> lantern_photo_engine::Result<Value> {
    let index =
        s.documents().iter().position(|st| st.doc.id == doc_id).ok_or_else(|| lantern_photo_engine::EngineError::Other("the raw document was closed".into()))?;
    let path = s.documents().get(index).and_then(|st| st.path.clone());
    // The resolution it opened with (Preferences › Raw Defaults), which re-developing keeps.
    if let Some(st) = s.documents().get(index) {
        r.document.resolution_dpi = st.doc.resolution_dpi;
    }
    s.close(index);
    let (opened, _) = s.open_document(r.document, path);
    let replacement = s.documents().get(opened).ok_or(lantern_photo_engine::EngineError::NoDocument)?.doc.id;
    let index = match s.execute("document.move", json!({"document": opened, "to": index})) {
        Ok(moved) => moved.get("document").and_then(Value::as_u64).map_or(opened, |i| i as usize),
        Err(_) => opened,
    };
    s.set_active(index);
    Ok(json!({"document": index, "docId": replacement.0, "previous": doc_id.0, "warnings": r.warnings, "wb": wb}))
}

/// After the re-develop: keep the old document's view (zoom, scroll) on the new one, report
/// the import's notes, then apply the remaining settings.
pub(super) fn finish_redevelop(
    app: &mut LanternPhotoApp,
    params: &CameraRaw,
    raw: &RawOpen,
    v: &Value,
    defaults: &lantern_photo_engine::prefs::RawDefaults,
) -> Result<Value, String> {
    // A preceding completion (for example Save and Close) may have shifted the tab indices.
    // Validate identity before remapping views, filtering or marking any document unmodified.
    let replacement = v.get("docId").and_then(Value::as_u64).map(lantern_photo_doc::DocId).ok_or("the re-develop returned no document identity")?;
    let index = document_index(app, replacement).ok_or("the re-developed document was closed")?;
    for id in app.view_docs.iter_mut().filter(|id| **id == raw.document) {
        *id = replacement;
    }
    let warnings: Vec<String> =
        v.get("warnings").and_then(Value::as_array).map(|a| a.iter().filter_map(|w| w.as_str().map(str::to_string)).collect()).unwrap_or_default();
    crate::notices::io_warnings(app, &format!("Opened {}", raw.name), &without_develop_note(&warnings));
    let mut rest = params.clone();
    rest.exposure = 0.0;
    rest.shadows = 0.0;
    rest.highlights = 0.0;
    rest.clarity = 0.0;
    rest.texture = 0.0;
    rest.dehaze = 0.0;
    if v.get("wb").and_then(Value::as_bool) == Some(true) {
        rest.temperature = 0.0;
        rest.tint = 0.0;
    }
    finish_open_raw(app, index, rest, Some(true), raw, defaults)
}

/// The other settings as one Camera Raw step on document `index`, then the Camera Raw Defaults'
/// conversions, then the document is marked unmodified (developing is part of opening). The
/// step runs like any filter (in the background in the desktop app); the conversions follow and
/// the document is marked unmodified when it lands. The step works on the developed ProPhoto
/// pixels the dialog previewed, and the conversion to the workflow space comes last, as in
/// Camera Raw.
fn finish_open_raw(
    app: &mut LanternPhotoApp,
    index: usize,
    mut rest: CameraRaw,
    redeveloped: Option<bool>,
    raw: &RawOpen,
    d: &lantern_photo_engine::prefs::RawDefaults,
) -> Result<Value, String> {
    app.session.set_active(index);
    app.sync_views();
    let mut result = json!({"document": index, "redeveloped": redeveloped.unwrap_or(false)});
    let mut applied = output_sharpening(d, &mut rest);
    applied.extend(raw_conversions(d));
    if !applied.is_empty() {
        result["defaults"] = json!(applied);
    }
    if !rest.is_identity() {
        let layer = app.session.active().and_then(|st| st.active_layer).ok_or("no layer to develop")?;
        let mut p = non_defaults(&rest);
        p["layer"] = json!(layer.0);
        let r = app.run("filter.cameraRaw", p)?;
        if r.get("pending").and_then(Value::as_bool) == Some(true)
            && let Some(job) = r.get("job").and_then(Value::as_u64)
        {
            let job = lantern_photo_engine::jobs::JobId(job);
            app.raw_redevelop.push(Redevelop {
                job,
                params: rest.clone(),
                raw: raw.clone(),
                filter_step: true,
                defaults: d.clone(),
                back_to_filmstrip: None,
                remember: false,
            });
            result["filter"] = r;
            mark_unmodified(app, index);
            return Ok(result);
        }
        result["filter"] = r;
    }
    // The Camera Raw step has landed: a failed conversion is reported, and the open still
    // completes (a second Open would apply the step twice).
    if let Err(e) = apply_raw_conversions(app, index, d) {
        crate::notices::error(app, format!("{}: {e}", raw.name));
    }
    mark_unmodified(app, index);
    Ok(result)
}

/// A raw that opened without the dialog (Camera Raw Defaults › Open in Camera Raw off): its
/// sidecar's settings develop it as the dialog's Open would, and the Camera Raw Defaults apply.
/// `warnings` are the import's; only a developed raw qualifies.
pub fn opened_without_dialog(app: &mut LanternPhotoApp, index: usize, name: &str, path: Option<&str>, warnings: &[String]) {
    if !warnings.iter().any(|w| w.contains(lantern_photo_io::raw::DEVELOPED_NOTE)) {
        return;
    }
    let Some(document) = app.session.documents().get(index).map(|st| st.doc.id) else { return };
    let method = lantern_photo_io::raw::developed_demosaic(warnings).unwrap_or_else(|| app.session.prefs().raw_defaults.demosaic.method());
    let mut raw = RawOpen {
        document,
        name: name.to_string(),
        path: path.map(str::to_string),
        bytes: None,
        decoded: None,
        developed_with: method,
        demosaic: method,
        crop: None,
        marks: Default::default(),
        trash: false,
    };
    let mut params = CameraRaw::default();
    let sidecar = path.and_then(|path| read_configured_sidecar(app, path)).map(|(loaded, report, _)| {
        raw.crop = report.crop;
        raw.marks = report.marks;
        loaded
    });
    if let Some(loaded) = &sidecar {
        params = loaded.clone();
    } else if app.session.prefs().raw_defaults.apply_auto_tone
        && let Some(px) = app.session.active().and_then(|st| st.doc.layer(st.active_layer?)).and_then(|l| l.surface()).map(|s| sample_pixels(s, 512))
    {
        lantern_photo_algo::camera_raw::auto_tone(&px, &mut params);
    }
    let r = if params.is_identity() && raw.crop.is_none() {
        let defaults = app.session.prefs().raw_defaults.clone();
        finish_open_raw(app, index, params, None, &raw, &defaults)
    } else {
        commit_open_raw(app, &params, &raw, sidecar.as_ref())
    };
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Every k-th pixel of a surface's content, k chosen so the longer side has about `max_side`
/// samples: enough for a histogram (Auto tone) without reading a whole raw.
pub(super) fn sample_pixels(surf: &lantern_photo_raster::Surface, max_side: usize) -> Vec<[f32; 4]> {
    let area = surf.content_bounds();
    let (w, h) = (area.x1.saturating_sub(area.x0).max(0) as usize, area.y1.saturating_sub(area.y0).max(0) as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let k = w.max(h).div_ceil(max_side.max(1)).max(1);
    let mut out = Vec::with_capacity(w.div_ceil(k) * h.div_ceil(k));
    let mut row = vec![[0.0f32; 4]; w];
    for y in (0..h).step_by(k) {
        let yy = area.y0.saturating_add(y as i32);
        surf.read_rgba_into(Rect::new(area.x0, yy, area.x1, yy.saturating_add(1)), &mut row);
        out.extend(row.iter().step_by(k).copied());
    }
    out
}

fn mark_unmodified(app: &mut LanternPhotoApp, index: usize) {
    let active = app.session.active_index();
    app.session.set_active(index);
    if let Some(st) = app.session.active_mut() {
        st.saved_revision = st.revision;
    }
    if let Some(i) = active {
        app.session.set_active(i);
    }
    app.sync_views();
}

/// A finished background re-develop ([`REDEVELOP_JOB`]) or open-time Camera Raw step. `true`
/// when the event was one of those (handled here).
pub fn on_redevelop_event(app: &mut LanternPhotoApp, e: &lantern_photo_engine::jobs::JobEvent) -> bool {
    let Some(at) = app.raw_redevelop.iter().position(|r| r.job == e.id) else { return false };
    let pending = app.raw_redevelop.remove(at);
    if pending.filter_step {
        // The Camera Raw Defaults' conversions follow the Camera Raw step, whatever its outcome:
        // the document still opens in the workflow's colour space and depth.
        if let Some(index) = e.document.and_then(|id| document_index(app, id)) {
            let active = app.session.active_index();
            if let Err(err) = apply_raw_conversions(app, index, &pending.defaults) {
                crate::notices::error(app, format!("{}: {err}", pending.raw.name));
            }
            if let Some(i) = active {
                app.session.set_active(i);
            }
            if matches!(e.outcome, lantern_photo_engine::jobs::JobOutcome::Done(_)) {
                mark_unmodified(app, index);
            }
            app.sync_views();
        }
        // The usual filter reporting still applies.
        return false;
    }
    match &e.outcome {
        lantern_photo_engine::jobs::JobOutcome::Done(v) => match finish_redevelop(app, &pending.params, &pending.raw, v, &pending.defaults) {
            Ok(_) => {
                if pending.remember {
                    lantern::imaging::ui::raw_develop::RawDevelopWorkspace::remember_previous(app.ctx(), &pending.params);
                }
                app.ui.status = crate::i18n::fmt(tl!("Opened {name}"), &[("name", &pending.raw.name)]);
                app.ui.status_error = false;
            }
            Err(err) => crate::notices::error(app, format!("{}: {err}", e.label)),
        },
        lantern_photo_engine::jobs::JobOutcome::Failed(err) => {
            // The document stays open, developed with the defaults; from the dialog, it goes back
            // to the filmstrip with its settings, which may have no sidecar to keep them.
            if let Some(original) = pending.back_to_filmstrip
                && document_index(app, pending.raw.document).is_some()
            {
                let document = pending.raw.document;
                let mut held = super::filmstrip::HeldRaw::new(app, pending.raw);
                held.kept = Some((pending.params, original));
                app.raw_shelf.push(held);
                super::filmstrip::retain_decode(app, document);
            }
            app.sync_views();
            crate::notices::error(app, format!("{}: {err}", e.label));
        }
        lantern_photo_engine::jobs::JobOutcome::Cancelled => {
            app.ui.status = crate::i18n::fmt(tl!("Canceled {label}"), &[("label", &e.label)]);
            app.ui.status_error = false;
        }
    }
    true
}

/// Cancel: closes the dialog; for the open-time dialog also the documents it was opening (every
/// raw in its filmstrip).
pub(super) fn cancel(app: &mut LanternPhotoApp) {
    #[cfg(not(target_arch = "wasm32"))]
    cancel_decode(app);
    let Some(d) = app.raw.take() else { return };
    if let (Target::OpenRaw, Some(raw)) = (d.target, &d.raw_open) {
        let mut opening: Vec<_> = std::mem::take(&mut app.raw_shelf).into_iter().map(|h| h.raw.document).collect();
        opening.push(raw.document);
        for id in opening {
            if let Some(index) = document_index(app, id) {
                app.session.close(index);
            }
        }
        app.sync_views();
        app.ui.status = crate::i18n::fmt(tl!("Canceled opening {name}"), &[("name", &raw.name)]);
        app.ui.status_error = false;
    }
}

/// What limits the preview: the document selection (a new filter applies through it, as the
/// engine does), a smart object's filter mask, or nothing.
pub(super) enum Coverage {
    Selection,
    Mask(lantern_photo_doc::LayerMask),
    None,
}

pub fn open(app: &mut LanternPhotoApp, ctx: &egui::Context) -> Result<(), String> {
    if lantern_photo_engine::color_channels::selected(&app.session).is_some_and(|c| c.len() > 1) {
        return Err("RAW Develop requires the composite or one colour channel".into());
    }
    lantern_photo_engine::commands::find("filter.cameraRaw").map(|c| (c.enabled)(&app.session)).unwrap_or(Err("unknown command".into()))?;
    let (layer, surf, _) = crate::distort_ui::active_pixels(app)?;
    open_pixels(app, ctx, layer, surf, CameraRaw::default(), Coverage::Selection, Target::NewFilter)
}

/// Opens Camera Raw on smart filter `index` of smart layer `layer`, with its stored settings and
/// the pixels below it; OK updates that filter (`layer.smartFilter.setParams`), as double-clicking
/// a Camera Raw smart filter does in Photoshop.
pub fn open_smart_filter(app: &mut LanternPhotoApp, ctx: &egui::Context, layer: LayerId, index: usize) -> Result<(), String> {
    use lantern_photo_engine::lens_cmds::{RAW, raw_params};
    let st = app.session.active().ok_or("no document")?;
    let Some(lantern_photo_doc::LayerContent::Smart(sm)) = st.doc.layer(layer).map(|l| &l.content) else {
        return Err("the layer is not a smart object".into());
    };
    let filter = sm.smart_filters.get(index).ok_or("no such smart filter")?;
    if filter.command != RAW {
        return Err("the smart filter is not a RAW Develop filter".into());
    }
    let params = raw_params(RAW, &filter.params).map_err(|e| e.to_string())?;
    let surf = lantern_photo_engine::smart_cmds::render_below_filter(&st.doc, sm, index)
        .map_err(|e| e.to_string())?
        .ok_or("the smart object's contents are unavailable (missing linked file?)")?;
    let coverage = sm.filter_mask.clone().filter(|m| m.enabled).map_or(Coverage::None, Coverage::Mask);
    open_pixels(app, ctx, layer, surf, params, coverage, Target::SmartFilter(index))
}

/// Largest RAW file re-read for a tuned develop: the RAW decoder's default allocation ceiling
/// (`lantern_photo_raw::Limits::default().max_alloc`, 2 GiB), which the decode's buffers exceed for any file this large.
#[cfg(not(target_arch = "wasm32"))]
const MAX_RAW_REREAD_BYTES: u64 = 2 << 30;

/// The bytes of the regular file at `path`, at most [`MAX_RAW_REREAD_BYTES`]: the opened handle
/// must be a regular file, so a pathname swapped for a never-ending device is refused, and reading
/// stops one byte past the cap.
#[cfg(not(target_arch = "wasm32"))]
fn read_raw_file(path: &str, cancelled: impl Fn() -> bool) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, ErrorKind, Read};
    let file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "not a regular file"));
    }
    if metadata.len() > MAX_RAW_REREAD_BYTES {
        return Err(Error::new(ErrorKind::InvalidData, "file is too large"));
    }
    let expected = usize::try_from(metadata.len()).map_err(|_| Error::new(ErrorKind::InvalidData, "file is too large"))?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(expected).map_err(|_| Error::new(ErrorKind::OutOfMemory, "cannot reserve RAW read buffer"))?;
    let mut file = file.take(MAX_RAW_REREAD_BYTES + 1);
    let mut chunk = vec![0; 256 * 1024];
    loop {
        if cancelled() {
            return Err(Error::new(ErrorKind::Interrupted, "RAW read cancelled"));
        }
        match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    if bytes.len() as u64 > MAX_RAW_REREAD_BYTES {
        return Err(Error::new(ErrorKind::InvalidData, "file is too large"));
    }
    Ok(bytes)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod read_tests {
    use super::*;

    #[test]
    fn an_oversized_raw_file_is_refused_from_its_length_without_reading_it() {
        let path = std::env::temp_dir().join(format!("pc-raw-reread-{}", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        // Sparse: one byte past the cap, never stored or read.
        file.set_len(MAX_RAW_REREAD_BYTES + 1).unwrap();
        let e = read_raw_file(path.to_str().unwrap(), || false).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_small_raw_file_reads_back() {
        let path = std::env::temp_dir().join(format!("pc-raw-reread-small-{}", std::process::id()));
        std::fs::write(&path, [5u8; 6]).unwrap();
        let bytes = read_raw_file(path.to_str().unwrap(), || false);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(bytes.unwrap(), vec![5u8; 6]);
    }

    #[test]
    fn a_raw_read_can_be_cancelled_between_chunks() {
        let path = std::env::temp_dir().join(format!("pc-raw-reread-cancelled-{}", std::process::id()));
        std::fs::write(&path, vec![0; 512 * 1024]).unwrap();
        let checked = std::cell::Cell::new(false);
        let error = read_raw_file(path.to_str().unwrap(), || checked.replace(true)).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    }
}
