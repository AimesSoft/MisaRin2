//! Plugin manager, store, detail media, floating cards, and modal command handlers.

use crate::core_state::{parse_floating_card_actions_json, parse_plugin_modal_fields_json};
use crate::plugin_manager::default_plugin_modal_state;
use crate::{mem_images, native_bridge};
use bern::CommandError;
use misa_rin_protocol::misarin::{DialogKind, FloatingCardState, PluginModalState};
use serde_json::{Value, json};

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // External Plugins Runtime & Declarative Plugin UI
    // =========================================================================

    pub(super) fn cmd_refresh_plugins(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins.refresh();
            core.reload_3d_plugin_hosts();
            core.sync_bucket_texture_plugins();
            core.plugins.last_notice = "已刷新插件列表".to_string();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_refresh_plugin_store(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_plugins {
                return Ok(());
            }
            core.plugins.refresh_store();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_install_store_plugin(
        &mut self,
        plugin_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins
                .install_store_plugin(&plugin_id)
                .map_err(|e| CommandError::new("plugin_store_install_failed", e))?;
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_set_plugin_enabled(
        &mut self,
        plugin_id: String,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let was_disabled = core
                .plugins
                .set_enabled(&plugin_id, enabled)
                .map_err(|e| CommandError::new("plugin_error", e))?;
            if was_disabled || !enabled {
                core.cleanup_disabled_plugin(&plugin_id);
            }
            let synced = core.sync_brush_pack_plugins();
            let synced_pal = core.sync_palette_pack_plugins();
            core.sync_bucket_texture_plugins();
            if synced == 0 && synced_pal == 0 {
                core.status_notice = core.plugins.last_notice.clone();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_install_plugin_from_path(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _id = core
                .plugins
                .install_from_path(&path)
                .map_err(|e| CommandError::new("plugin_install_failed", e))?;
            core.reload_3d_plugin_hosts();
            let imported = core.sync_brush_pack_plugins();
            let imported_pal = core.sync_palette_pack_plugins();
            core.sync_bucket_texture_plugins();
            if imported == 0 && imported_pal == 0 {
                core.status_notice = core.plugins.last_notice.clone();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_uninstall_plugin(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cleanup_disabled_plugin(&plugin_id);
            core.plugins
                .uninstall(&plugin_id)
                .map_err(|e| CommandError::new("plugin_uninstall_failed", e))?;
            core.reload_3d_plugin_hosts();
            core.sync_brush_pack_plugins();
            core.sync_palette_pack_plugins();
            core.sync_bucket_texture_plugins();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_open_plugin_detail(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins
                .open_detail(&plugin_id)
                .map_err(|e| CommandError::new("plugin_detail_open_failed", e))
        })
    }

    pub(super) fn cmd_refresh_plugin_detail(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins.refresh_detail();
            Ok(())
        })
    }

    pub(super) fn cmd_select_plugin_detail_media(
        &mut self,
        index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.plugins.select_detail_media(index);
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_plugin_detail_gif_playing(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.plugins.toggle_detail_gif_playing();
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_detail_tick_gif(&mut self, dt_ms: i64) -> Result<(), CommandError> {
        let advanced = {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let changed = guard.plugins.tick_detail_gif(dt_ms);
            if changed {
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.sync.fonts_revision,
                    &mut self.sync.actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_logs.revision,
                    &self.runtime_logs.notice,
                );
            }
            changed
        };
        if !advanced {
            self.sync.last_wake_quiet = true;
        }
        Ok(())
    }

    pub(super) fn cmd_open_external_url(&mut self, url: String) -> Result<(), CommandError> {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://") {
            return Err(CommandError::new(
                "invalid_external_url",
                "仅允许打开 https:// 安全链接",
            ));
        }
        #[cfg(target_family = "wasm")]
        {
            if crate::web_plugin_bridge::open_external_url(trimmed) {
                Ok(())
            } else {
                Err(CommandError::new(
                    "open_external_url_failed",
                    "无法在浏览器中打开链接",
                ))
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            bern::platform::open_https(trimmed)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_upload_brush_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.upload_brush_to_plugin_repo(
                id,
                name,
                author,
                version,
                description,
                source_path,
                use_selected_brush,
                repo_or_output_dir,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_upload_palette_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.upload_palette_to_plugin_repo(
                id,
                name,
                author,
                version,
                description,
                source_path,
                use_active_palette,
                repo_or_output_dir,
            )
        })
    }

    pub(super) fn cmd_invoke_plugin_menu(
        &mut self,
        plugin_id: String,
        action_id: String,
        payload_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_plugins {
                return Ok(());
            }
            let payload = if payload_json.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str::<Value>(&payload_json).unwrap_or_else(|_| json!({}))
            };
            core.plugins
                .invoke_hook(
                    &plugin_id,
                    "onMenuAction",
                    vec![Value::String(action_id), payload],
                )
                .map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_plugin_open_floating_card(
        &mut self,
        plugin_id: String,
        card_id: String,
        title: String,
        subtitle: String,
        width: f64,
        height: f64,
        viewport_id: String,
        show_zoom_slider: bool,
        zoom: f64,
        zoom_min: f64,
        zoom_max: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let cid = if card_id.trim().is_empty() {
                let seq = core.next_card_seq;
                core.next_card_seq = core.next_card_seq.wrapping_add(1);
                format!("{plugin_id}_card_{seq}")
            } else {
                card_id.trim().to_string()
            };
            let actions = parse_floating_card_actions_json(&actions_json);
            let z = core.next_card_z_order;
            core.next_card_z_order += 1;
            let min_z = zoom_min.max(0.05);
            let max_z = zoom_max.max(min_z);
            let clamped_zoom = zoom.clamp(min_z, max_z);

            if let Some(existing) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                existing.plugin_id = plugin_id;
                existing.title = title;
                existing.subtitle = subtitle;
                existing.width = width.clamp(180.0, 1600.0);
                existing.height = height.clamp(160.0, 1400.0);
                existing.z_order = z;
                existing.viewport_id = viewport_id;
                existing.show_zoom_slider = show_zoom_slider;
                existing.zoom = clamped_zoom;
                existing.zoom_min = min_z;
                existing.zoom_max = max_z;
                existing.show_six_view_labels = show_six_view_labels;
                existing.actions = actions;
            } else {
                let cascade = (core.floating_cards.len() % 8) as f64 * 28.0;
                core.floating_cards.push(FloatingCardState {
                    id: cid.clone(),
                    plugin_id,
                    title,
                    subtitle,
                    x: 28.0 + cascade,
                    y: 28.0 + cascade,
                    width: width.clamp(180.0, 1600.0),
                    height: height.clamp(160.0, 1400.0),
                    z_order: z,
                    viewport_id,
                    viewport_revision: 0,
                    viewport_url: mem_images::blank_placeholder(),
                    show_zoom_slider,
                    zoom: clamped_zoom,
                    zoom_min: min_z,
                    zoom_max: max_z,
                    show_six_view_labels,
                    actions,
                });
            }
            crate::core_state::open_floating_card_window(&cid);
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_update_floating_card(
        &mut self,
        card_id: String,
        title: String,
        subtitle: String,
        zoom: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) else {
                return Err(CommandError::new("not_found", "未找到悬浮卡片"));
            };
            if !title.is_empty() {
                card.title = title;
            }
            card.subtitle = subtitle;
            if zoom.is_finite() && zoom > 0.0 {
                card.zoom = zoom.clamp(card.zoom_min.max(0.05), card.zoom_max.max(0.05));
            }
            card.show_six_view_labels = show_six_view_labels;
            if !actions_json.trim().is_empty() {
                card.actions = parse_floating_card_actions_json(&actions_json);
            }
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_close_floating_card(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.close_floating_card(&card_id);
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_focus_floating_card(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.focus_floating_card(&card_id);
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_move_floating_card(
        &mut self,
        card_id: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.move_floating_card(&card_id, dx, dy);
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_set_floating_card_zoom(
        &mut self,
        card_id: String,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_floating_card_zoom(&card_id, zoom);
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_card_action(
        &mut self,
        card_id: String,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(plugin_id) = core
                .floating_cards
                .iter()
                .find(|c| c.id == card_id)
                .map(|c| c.plugin_id.clone())
            else {
                if action_id == "close" {
                    crate::core_state::close_floating_card_window(&card_id);
                    return Ok(());
                }
                return Err(CommandError::new("not_found", "未找到悬浮卡片"));
            };
            if action_id == "close" && !core.plugins.is_enabled(&plugin_id) {
                core.close_floating_card(&card_id);
                return Ok(());
            }
            let hook_res = core.plugins.invoke_hook(
                &plugin_id,
                "onCardAction",
                vec![
                    Value::String(card_id.clone()),
                    Value::String(action_id.clone()),
                    json!({}),
                ],
            );
            if action_id == "close" {
                if core.floating_cards.iter().any(|c| c.id == card_id) {
                    core.close_floating_card(&card_id);
                } else {
                    crate::core_state::close_floating_card_window(&card_id);
                }
                return Ok(());
            }
            hook_res.map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_plugin_open_modal(
        &mut self,
        plugin_id: String,
        modal_id: String,
        title: String,
        description: String,
        viewport_id: String,
        fields_json: String,
        primary_action_id: String,
        primary_action_label: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let vp_rev = if viewport_id.trim().is_empty() {
                0
            } else {
                native_bridge::viewport3d_revision(&viewport_id) as i64
            };
            core.plugin_modal = PluginModalState {
                active: true,
                plugin_id,
                modal_id,
                title,
                description,
                viewport_id,
                viewport_revision: vp_rev,
                viewport_url: mem_images::blank_placeholder(),
                fields: parse_plugin_modal_fields_json(&fields_json),
                primary_action_id,
                primary_action_label,
            };
            core.active_dialog = DialogKind::PluginModal;
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_modal_set_field(
        &mut self,
        field_id: String,
        value_text: String,
        value_num: f64,
        value_bool: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(field) = core
                .plugin_modal
                .fields
                .iter_mut()
                .find(|f| f.id == field_id)
            {
                field.value_text = value_text;
                if value_num.is_finite() {
                    field.value_num =
                        value_num.clamp(field.min_num, field.max_num.max(field.min_num));
                }
                field.value_bool = value_bool;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_plugin_modal_action(
        &mut self,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.plugin_modal.active {
                return Err(CommandError::new("invalid_state", "当前无打开的插件弹窗"));
            }
            if action_id == "close" {
                core.plugin_modal = default_plugin_modal_state();
                if core.active_dialog == DialogKind::PluginModal {
                    core.active_dialog = DialogKind::None;
                }
                return Ok(());
            }
            let plugin_id = core.plugin_modal.plugin_id.clone();
            let modal_id = core.plugin_modal.modal_id.clone();
            let mut fields_map = serde_json::Map::new();
            for f in &core.plugin_modal.fields {
                fields_map.insert(
                    f.id.clone(),
                    json!({
                        "text": f.value_text,
                        "num": f.value_num,
                        "bool": f.value_bool,
                    }),
                );
            }
            core.plugins
                .invoke_hook(
                    &plugin_id,
                    "onModalAction",
                    vec![
                        Value::String(modal_id),
                        Value::String(action_id),
                        json!({ "fields": fields_map }),
                    ],
                )
                .map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }
}
