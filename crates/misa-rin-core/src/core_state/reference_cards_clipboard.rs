//! Reference card pixel sampling/freezing, RGBA layer builders, and OS/internal clipboard operations.

use super::*;

impl CoreState {
    /// Resolve a reference image card by `card_id` (or fall back to `active_reference_id` when empty).
    pub fn resolve_reference_card(&self, card_id: &str) -> Option<&LiveReferenceCard> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        self.reference_cards.iter().find(|c| c.id == target_id)
    }

    /// Mutably resolve a reference image card by `card_id` (or fall back to `active_reference_id` when empty).
    pub fn resolve_reference_card_mut(&mut self, card_id: &str) -> Option<&mut LiveReferenceCard> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.clone()
        } else {
            card_id.to_string()
        };
        if target_id.is_empty() {
            return None;
        }
        self.reference_cards.iter_mut().find(|c| c.id == target_id)
    }

    /// Synchronize the lock-free `HAS_LIVE_CANVAS_REF` bridge flag so pixel edits only bump
    /// `REF_BRIDGE_REVISION` when at least one live canvas-linked reference card is active.
    pub fn sync_live_canvas_ref_flag(&self) {
        let has_live = self.reference_cards.iter().any(|c| {
            c.source_doc_id
                .as_deref()
                .is_some_and(|doc_id| self.documents.iter().any(|d| d.id == doc_id))
        });
        crate::native_bridge::set_has_live_canvas_ref(has_live);
    }

    /// Resolve a reference image card's effective pixel dimensions (live source document dims if linked).
    pub fn resolve_reference_card_dims(&self, card_id: &str) -> Option<(u32, u32)> {
        let card = self.resolve_reference_card(card_id)?;
        if let Some(doc_id) = card.source_doc_id.as_deref() {
            if let Some(doc) = self.documents.iter().find(|d| d.id == doc_id) {
                return Some((doc.width, doc.height));
            }
        }
        Some((card.img_width, card.img_height))
    }

    /// Copy straight RGBA8 pixels for a reference card into `out_buf`.
    /// When the card is live-linked to an open source document, reads directly from the document's
    /// up-to-date composite cache with zero PNG encoding or redundant full-buffer clones.
    pub fn copy_reference_card_rgba_into(
        &mut self,
        card_id: &str,
        out_buf: &mut [u8],
    ) -> Result<(u32, u32, usize), (u32, u32, usize)> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return Ok((0, 0, 0));
        }
        let Some(card_idx) = self.reference_cards.iter().position(|c| c.id == target_id) else {
            return Ok((0, 0, 0));
        };
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            let w = doc.width;
            let h = doc.height;
            let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
            if required == 0 {
                return Ok((0, 0, 0));
            }
            if out_buf.len() < required {
                return Err((w, h, required));
            }
            let written = doc.write_composite_rgba_into(&mut out_buf[..required], false);
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Ok((w, h, written));
        }

        let card = &self.reference_cards[card_idx];
        let w = card.img_width;
        let h = card.img_height;
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if required == 0 || card.rgba.len() < required {
            return Ok((0, 0, 0));
        }
        if out_buf.len() < required {
            return Err((w, h, required));
        }
        out_buf[..required].copy_from_slice(&card.rgba[..required]);
        Ok((w, h, required))
    }

    /// Read straight RGBA8 pixels for a reference card into an owned `Vec<u8>`.
    pub fn read_reference_card_rgba_vec(&mut self, card_id: &str) -> Option<(u32, u32, Vec<u8>)> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        let card_idx = self
            .reference_cards
            .iter()
            .position(|c| c.id == target_id)?;
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            let w = doc.width;
            let h = doc.height;
            if w == 0 || h == 0 {
                return None;
            }
            let rgba = doc.ensure_composite_rgba(false);
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Some((w, h, rgba));
        }

        let card = &self.reference_cards[card_idx];
        let w = card.img_width;
        let h = card.img_height;
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if required == 0 || card.rgba.len() < required {
            return None;
        }
        Some((w, h, card.rgba[..required].to_vec()))
    }

    /// Freeze any live canvas-linked reference cards pointing to `doc_id` before closing/replacing
    /// that document, persisting its last composited RGBA frame into the card so it stays intact.
    pub fn freeze_reference_cards_for_doc(&mut self, doc_id: &str) {
        let has_linked = self
            .reference_cards
            .iter()
            .any(|c| c.source_doc_id.as_deref() == Some(doc_id));
        if !has_linked {
            return;
        }
        let frozen_frame = self
            .documents
            .iter_mut()
            .find(|d| d.id == doc_id)
            .map(|doc| {
                let w = doc.width;
                let h = doc.height;
                let rgba = doc.ensure_composite_rgba(false);
                (w, h, rgba)
            });

        for card in &mut self.reference_cards {
            if card.source_doc_id.as_deref() == Some(doc_id) {
                if let Some((w, h, ref rgba)) = frozen_frame {
                    card.img_width = w;
                    card.img_height = h;
                    card.rgba = rgba.clone();
                    card.image_url =
                        mem_images::put_thumbnail(&format!("ref/{}", card.id), rgba, w, h, 512);
                }
                card.source_doc_id = None;
                card.revision = card.revision.saturating_add(1);
            }
        }
        self.sync_live_canvas_ref_flag();
        crate::native_bridge::bump_ref_revision();
    }

    /// Sample an opaque ARGB pixel (`0xFFRRGGBB`) from a reference image card at normalized `(u, v)` in `0..=1`.
    pub fn sample_reference_card_argb(&mut self, card_id: &str, u: f64, v: f64) -> Option<u32> {
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        let card_idx = self
            .reference_cards
            .iter()
            .position(|c| c.id == target_id)?;
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            if doc.width == 0 || doc.height == 0 {
                return None;
            }
            doc.ensure_composite_cache_rgba();
            let w = doc.width;
            let h = doc.height;
            let max_x = w.saturating_sub(1) as usize;
            let max_y = h.saturating_sub(1) as usize;
            let x = ((u.clamp(0.0, 1.0) * (w as f64)).floor() as usize).min(max_x);
            let y = ((v.clamp(0.0, 1.0) * (h as f64)).floor() as usize).min(max_y);
            let off = (y * w as usize + x) * 4;
            if off + 3 >= doc.composite_cache_rgba.len() {
                return None;
            }
            let r = doc.composite_cache_rgba[off] as u32;
            let g = doc.composite_cache_rgba[off + 1] as u32;
            let b = doc.composite_cache_rgba[off + 2] as u32;
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Some(0xFF00_0000 | (r << 16) | (g << 8) | b);
        }

        let card = &self.reference_cards[card_idx];
        if card.img_width == 0 || card.img_height == 0 {
            return None;
        }
        let max_x = card.img_width.saturating_sub(1) as usize;
        let max_y = card.img_height.saturating_sub(1) as usize;
        let x = ((u.clamp(0.0, 1.0) * (card.img_width as f64)).floor() as usize).min(max_x);
        let y = ((v.clamp(0.0, 1.0) * (card.img_height as f64)).floor() as usize).min(max_y);
        let off = (y * card.img_width as usize + x) * 4;
        if off + 3 >= card.rgba.len() {
            return None;
        }
        let r = card.rgba[off] as u32;
        let g = card.rgba[off + 1] as u32;
        let b = card.rgba[off + 2] as u32;
        Some(0xFF00_0000 | (r << 16) | (g << 8) | b)
    }

    /// Update a reference card's viewport transform from the native viewer bridge.
    pub fn update_reference_card_view_bridge(
        &mut self,
        card_id: &str,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> bool {
        if !zoom.is_finite() || !pan_x.is_finite() || !pan_y.is_finite() {
            return false;
        }
        let clamped_zoom = zoom.clamp(REF_CARD_ZOOM_MIN, REF_CARD_ZOOM_MAX);
        let Some(card) = self.resolve_reference_card_mut(card_id) else {
            return false;
        };
        let changed = (card.zoom - clamped_zoom).abs() > 1e-6
            || (card.pan_x - pan_x).abs() > 1e-4
            || (card.pan_y - pan_y).abs() > 1e-4;
        if changed {
            card.zoom = clamped_zoom;
            card.pan_x = pan_x;
            card.pan_y = pan_y;
            self.bridge_mutated = true;
        }
        changed
    }
}

pub fn make_layer_from_rgba(
    name: impl Into<String>,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> LiveLayer {
    let off_x = (canvas_w as i32 - img_w as i32) / 2;
    let off_y = (canvas_h as i32 - img_h as i32) / 2;
    make_layer_from_rgba_at(name, rgba, img_w, img_h, canvas_w, canvas_h, off_x, off_y)
}

pub fn make_layer_from_rgba_at(
    name: impl Into<String>,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    canvas_w: u32,
    canvas_h: u32,
    off_x: i32,
    off_y: i32,
) -> LiveLayer {
    let mut layer = LiveLayer::blank(name, canvas_w, canvas_h);
    let src_argb = rgba_to_argb(rgba);
    let cw = canvas_w as i32;
    let ch = canvas_h as i32;
    let sw = img_w as i32;
    let sh = img_h as i32;
    let dst_pixels = layer.pixels_mut();
    let dst_y0 = off_y.max(0);
    let dst_y1 = (off_y + sh).min(ch);
    let dst_x0 = off_x.max(0);
    let dst_x1 = (off_x + sw).min(cw);
    if dst_x0 < dst_x1 && dst_y0 < dst_y1 {
        let cw_u = canvas_w as usize;
        let sw_u = img_w as usize;
        for cy in dst_y0..dst_y1 {
            let sy = (cy - off_y) as usize;
            let src_row = sy * sw_u;
            let dst_row = (cy as usize) * cw_u;
            for cx in dst_x0..dst_x1 {
                let sx = (cx - off_x) as usize;
                if let Some(&px) = src_argb.get(src_row + sx) {
                    dst_pixels[dst_row + cx as usize] = px;
                }
            }
        }
    }
    layer.transform_source = crate::document::TransformSource::from_positioned_bitmap(
        || src_argb,
        (img_w, img_h),
        (off_x, off_y),
        (canvas_w, canvas_h),
    );
    layer.id = generate_layer_id();
    layer.thumb_dirty = true;
    layer
}

impl CoreState {
    /// Whether the clipboard currently holds an image usable for paste / new canvas.
    pub fn effective_has_clipboard_image(&self) -> bool {
        if self.os_clipboard_probe_available && self.os_clipboard_synced_from_app {
            self.has_os_clipboard_image
        } else {
            self.clipboard.is_some() || self.has_os_clipboard_image
        }
    }

    /// Start a metadata-only OS clipboard probe if the throttle allows it.
    ///
    /// Call this while holding the core lock, release the lock, then call
    /// `bern::platform::has_clipboard_image()` and feed the result to
    /// [`Self::apply_os_clipboard_image_probe`]. The Qt backend services this
    /// request synchronously on the UI thread, so calling the platform bridge
    /// while still holding the core lock can deadlock against a UI event that
    /// needs the same lock.
    pub fn begin_os_clipboard_image_probe(&mut self, force: bool) -> bool {
        #[cfg(target_family = "wasm")]
        {
            let _ = force;
            false
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let now_ms = crate::clock::now_monotonic_ms();
            if !force && (now_ms - self.last_clipboard_probe_ms) < 800.0 {
                return false;
            }
            self.last_clipboard_probe_ms = now_ms;
            true
        }
    }

    /// Apply the result of a previously started OS clipboard probe. Returns
    /// `true` when effective clipboard visibility changed.
    pub fn apply_os_clipboard_image_probe(
        &mut self,
        result: Result<bool, bern::CommandError>,
    ) -> bool {
        #[cfg(target_family = "wasm")]
        {
            let _ = result;
            false
        }
        #[cfg(not(target_family = "wasm"))]
        {
            match result {
                Ok(has) => {
                    let prev_effective = self.effective_has_clipboard_image();
                    self.os_clipboard_probe_available = true;
                    let became_available = !self.has_os_clipboard_image && has;
                    self.has_os_clipboard_image = has;
                    if became_available {
                        self.clipboard_revision = self.clipboard_revision.saturating_add(1);
                    }
                    self.effective_has_clipboard_image() != prev_effective || became_available
                }
                Err(_) => false,
            }
        }
    }

    /// Lightweight metadata-only probe of the OS system clipboard (no image decode,
    /// no iOS/Android paste prompt). Returns `true` when effective clipboard visibility changed.
    ///
    /// Prefer `begin_os_clipboard_image_probe` + `apply_os_clipboard_image_probe`
    /// when the caller owns the core lock so the platform call runs unlocked.
    pub fn refresh_os_clipboard_image_flag(&mut self, force: bool) -> bool {
        if !self.begin_os_clipboard_image_probe(force) {
            return false;
        }
        let result = bern::platform::has_clipboard_image();
        self.apply_os_clipboard_image_probe(result)
    }

    /// Compute placement offset `(off_x, off_y)` when pasting an image into the active document:
    /// - In-place `(origin_x, origin_y)` if the image matches our last in-app copy and overlaps the canvas.
    /// - Centered inside the active selection bounds if a selection exists.
    /// - Centered in the canvas otherwise.
    pub fn compute_paste_offset(
        &self,
        img_w: u32,
        img_h: u32,
        in_app_origin: Option<(i32, i32, Option<&str>)>,
    ) -> (i32, i32) {
        let doc = self.active_doc();
        let cw = doc.width as i32;
        let ch = doc.height as i32;
        let iw = img_w as i32;
        let ih = img_h as i32;
        if let Some((ox, oy, src_doc_id)) = in_app_origin {
            let same_doc = src_doc_id == Some(doc.id.as_str());
            let overlaps = ox < cw && oy < ch && (ox + iw) > 0 && (oy + ih) > 0;
            if same_doc || (src_doc_id.is_some() && overlaps) {
                return (ox, oy);
            }
        }
        let sel = doc.selection_state();
        if sel.has_selection && sel.bounds_w > 0 && sel.bounds_h > 0 {
            let off_x = sel.bounds_x as i32 + (sel.bounds_w as i32 - iw) / 2;
            let off_y = sel.bounds_y as i32 + (sel.bounds_h as i32 - ih) / 2;
            return (off_x, off_y);
        }
        ((cw - iw) / 2, (ch - ih) / 2)
    }

    /// Copy the active selection (cropped to selection bounds) or full active layer into
    /// both the OS system clipboard (best-effort) and the internal pixel cache.
    pub fn copy_selection_to_clipboard(&mut self) -> Result<(u32, u32), CommandError> {
        let (doc_id, region) = {
            let doc = self.active_doc_mut();
            let Some(region) = doc.copy_selected_region() else {
                return Err(CommandError::new("not_found", "没有选中的图层"));
            };
            (doc.id.clone(), region)
        };
        let rgba = argb_to_rgba(&region.pixels);
        let copied_to_os = encode_png_rgba(&rgba, region.width, region.height)
            .ok()
            .is_some_and(|png| bern::platform::copy_image(&png).is_ok());
        self.clipboard = Some(ClipboardPixels {
            width: region.width,
            height: region.height,
            origin_x: region.origin_x,
            origin_y: region.origin_y,
            source_doc_id: Some(doc_id),
            pixels: region.pixels,
        });
        if copied_to_os {
            self.has_os_clipboard_image = true;
            self.os_clipboard_synced_from_app = true;
        }
        self.clipboard_revision = self.clipboard_revision.saturating_add(1);
        Ok((region.width, region.height))
    }

    /// Read clipboard image from OS system clipboard first, falling back to internal pixel cache.
    /// Returns `(width, height, rgba, in_app_origin, from_system_clipboard)`.
    pub fn read_clipboard_rgba_for_paste(
        &mut self,
    ) -> Option<(u32, u32, Vec<u8>, Option<(i32, i32, Option<String>)>, bool)> {
        if let Ok(Some(png_bytes)) = bern::platform::read_clipboard_image() {
            if !png_bytes.is_empty() {
                if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_or_svg(
                    &png_bytes,
                    Some(self.svg_raster_size_px as u32),
                ) {
                    if decoded.width > 0 && decoded.height > 0 {
                        let argb = rgba_to_argb(&decoded.rgba);
                        let matched_origin = self.clipboard.as_ref().and_then(|clip| {
                            (clip.width == decoded.width
                                && clip.height == decoded.height
                                && clip.pixels == argb)
                                .then(|| (clip.origin_x, clip.origin_y, clip.source_doc_id.clone()))
                        });
                        if matched_origin.is_none() {
                            self.clipboard = Some(ClipboardPixels {
                                width: decoded.width,
                                height: decoded.height,
                                origin_x: 0,
                                origin_y: 0,
                                source_doc_id: None,
                                pixels: argb,
                            });
                            self.clipboard_revision = self.clipboard_revision.saturating_add(1);
                        }
                        self.has_os_clipboard_image = true;
                        return Some((
                            decoded.width,
                            decoded.height,
                            decoded.rgba,
                            matched_origin,
                            true,
                        ));
                    }
                }
            }
        }
        if let Some(clip) = self.clipboard.clone() {
            let rgba = argb_to_rgba(&clip.pixels);
            return Some((
                clip.width,
                clip.height,
                rgba,
                Some((clip.origin_x, clip.origin_y, clip.source_doc_id)),
                false,
            ));
        }
        self.has_os_clipboard_image = false;
        None
    }

    /// Paste clipboard image into the active document as a new layer above the selected layer.
    /// Returns `true` when sourced from the OS system clipboard.
    pub fn paste_clipboard_as_new_layer(&mut self) -> Result<bool, CommandError> {
        let limit = self.prefs.history_limit as usize;
        let locale = self.effective_locale_tag();
        let Some((img_w, img_h, rgba, origin, from_os)) = self.read_clipboard_rgba_for_paste()
        else {
            self.status_notice = crate::i18n::notice_clipboard_empty(locale);
            return Err(CommandError::new("empty_clipboard", "剪贴板为空"));
        };
        let (off_x, off_y) = self.compute_paste_offset(
            img_w,
            img_h,
            origin
                .as_ref()
                .map(|(ox, oy, id)| (*ox, *oy, id.as_deref())),
        );
        let doc = self.active_doc_mut();
        doc.push_undo(limit);
        let layer = make_layer_from_rgba_at(
            crate::i18n::pasted_layer_name(locale, doc.layers.len() + 1),
            &rgba,
            img_w,
            img_h,
            doc.width,
            doc.height,
            off_x,
            off_y,
        );
        let new_id = layer.id.clone();
        let insert_at = doc
            .selected_layer_index()
            .map(|i| i + 1)
            .unwrap_or(doc.layers.len());
        doc.layers.insert(insert_at, layer);
        doc.selected_layer_id = new_id;
        // Clear selection after pasting so the user can immediately paint or transform the new layer;
        // undo restores both the previous layer stack and the previous selection mask.
        if doc.selection_mask.is_some() {
            doc.set_selection_mask_owned(None);
            doc.mark_overlay_changed();
        }
        doc.mark_changed(true);
        self.schedule_thumbnail_refresh();
        Ok(from_os)
    }

    /// Create and activate a new canvas document sized to the clipboard image, placing the
    /// clipboard image onto its drawing layer (preserving transparency when present).
    pub fn create_new_canvas_from_clipboard(&mut self) -> Result<(u32, u32), CommandError> {
        let locale = self.effective_locale_tag();
        let Some((img_w, img_h, rgba, _origin, _from_os)) = self.read_clipboard_rgba_for_paste()
        else {
            self.status_notice = crate::i18n::notice_clipboard_empty(locale);
            return Err(CommandError::new("empty_clipboard", "剪贴板为空"));
        };
        if img_w == 0 || img_h == 0 || img_w > 16000 || img_h > 16000 {
            return Err(CommandError::invalid_params(
                "clipboard image dimensions must be in 1..=16000",
            ));
        }
        let _ = self.commit_text_session();
        let has_transparency = rgba.chunks_exact(4).any(|px| px[3] < 255);
        let title = crate::i18n::clipboard_canvas_title(locale, self.documents.len() + 1);
        let mut doc = LiveDocument::new_localized(title.clone(), img_w, img_h, 0xFFFF_FFFF, locale);
        if has_transparency {
            if let Some(bg) = doc.layers.first_mut() {
                bg.visible = false;
            }
        }
        let img_layer = make_layer_from_rgba_at(
            crate::i18n::pasted_layer_name(locale, 1),
            &rgba,
            img_w,
            img_h,
            img_w,
            img_h,
            0,
            0,
        );
        let img_layer_id = img_layer.id.clone();
        if doc.layers.len() > 1 {
            doc.layers[1] = img_layer;
        } else {
            doc.layers.push(img_layer);
        }
        doc.selected_layer_id = img_layer_id;
        doc.mark_changed(true);
        self.documents.push(doc);
        self.active_doc_index = self.documents.len() - 1;
        self.dismiss_text_layer_guard();
        self.reset_symmetry_axis_to_active_doc();
        self.export_options.width = img_w as i64;
        self.export_options.height = img_h as i64;
        self.active_dialog = DialogKind::None;
        self.schedule_thumbnail_refresh();
        self.status_notice = crate::i18n::notice_new_canvas_from_clipboard(locale, img_w, img_h);
        Ok((img_w, img_h))
    }
}

pub const REF_CARD_ZOOM_MIN: f64 = 0.35;
pub const REF_CARD_ZOOM_MAX: f64 = 8.0;

pub fn create_reference_card(
    title: impl Into<String>,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    count_existing: usize,
    source_doc_id: Option<String>,
) -> LiveReferenceCard {
    let id = format!("ref_{}", generate_project_id());
    let image_url = mem_images::put_thumbnail(&format!("ref/{id}"), &rgba, width, height, 512);
    LiveReferenceCard {
        id,
        title: title.into(),
        img_width: width,
        img_height: height,
        revision: 1,
        rgba,
        image_url,
        source_doc_id,
        pos_x: 48.0 + (count_existing as f64 * 28.0),
        pos_y: 72.0 + (count_existing as f64 * 28.0),
        width: (width as f64).clamp(160.0, 360.0),
        height: (height as f64).clamp(160.0, 360.0),
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
    }
}
