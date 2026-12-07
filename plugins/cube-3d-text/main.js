/**
 * MisaRin2 External Plugin: 3D Art Text Generator (cube-3d-text)
 *
 * Host entry hooks:
 *   - onMenuAction(actionId, payload)
 *   - onCardAction(cardId, actionId, payload)
 *   - onModalAction(modalId, actionId, payload)
 *
 * Drives MisaRin2's generic 3D Art Text host primitives via `await bern.cli("misarin.*", params)`.
 */

"use strict";

const PLUGIN_ID = "cube-3d-text";

/**
 * Triggered when the user invokes one of this plugin's registered menu items.
 * @param {string} actionId
 * @param {Record<string, unknown>} [payload]
 */
async function onMenuAction(actionId, payload) {
  const params = payload || {};

  if (actionId === "open_cube3d") {
    await bern.cli("misarin.host3d_open_cube3d_modal", {});
    return { ok: true, params };
  }

  return { ok: false, error: `Unknown menu action: ${actionId}` };
}

/**
 * Triggered by floating card actions (reserved for future detachable preview cards).
 * @param {string} cardId
 * @param {string} actionId
 * @param {Record<string, unknown>} [payload]
 */
async function onCardAction(cardId, actionId, payload) {
  if (actionId === "close") {
    await bern.cli("misarin.plugin_close_floating_card", {
      card_id: String(cardId || ""),
    });
    return { ok: true };
  }
  return {
    ok: false,
    error: `Card action not supported by ${PLUGIN_ID}: ${cardId}/${actionId}`,
    payload: payload || {},
  };
}

/**
 * Triggered by modal actions routed back to this plugin.
 * @param {string} modalId
 * @param {string} actionId
 * @param {Record<string, unknown>} [payload]
 */
async function onModalAction(modalId, actionId, payload) {
  const params = payload || {};

  switch (actionId) {
    case "set_output_size": {
      await bern.cli("misarin.cube3d_set_output_size", {
        width: Number(params.width || 1600),
        height: Number(params.height || 900),
      });
      return { ok: true };
    }

    case "set_fov": {
      await bern.cli("misarin.cube3d_set_fov", {
        fov_deg: Number(params.fov_deg ?? 35.0),
      });
      return { ok: true };
    }

    case "insert_layer": {
      await bern.cli("misarin.cube3d_insert_to_canvas_layer", {});
      return { ok: true };
    }

    case "export_file": {
      const format = String(params.format || "Png");
      const outputPath = String(params.output_path || "").trim();
      if (!outputPath) {
        return { ok: false, cancelled: true };
      }
      await bern.cli("misarin.cube3d_export_file", {
        format,
        output_path: outputPath,
      });
      return { ok: true, format, output_path: outputPath };
    }

    case "close": {
      await bern.cli("misarin.close_dialog", {});
      return { ok: true, modal_id: modalId };
    }

    default:
      return { ok: false, error: `Unknown modal action: ${actionId}` };
  }
}

if (typeof globalThis !== "undefined") {
  globalThis.__misarinPlugins = globalThis.__misarinPlugins || {};
  globalThis.__misarinPlugins[PLUGIN_ID] = {
    onMenuAction,
    onCardAction,
    onModalAction,
  };
}
