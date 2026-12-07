/**
 * MisaRin2 External Plugin: Minecraft 3D Reference Model (minecraft-bedrock-3d)
 *
 * Host entry hooks:
 *   - onMenuAction(actionId, payload)
 *   - onCardAction(cardId, actionId, payload)
 *   - onModalAction(modalId, actionId, payload)
 *
 * Drives MisaRin2's generic high-performance 3D host primitives via `await bern.cli("misarin.*", params)`.
 */

"use strict";

const PLUGIN_ID = "minecraft-bedrock-3d";

const MENU_MODEL_KIND = {
  open_steve: "Steve",
  open_alex: "Alex",
  open_cube: "Cube",
};

/**
 * Triggered when the user invokes one of this plugin's registered menu items.
 * @param {string} actionId
 * @param {Record<string, unknown>} [payload]
 */
async function onMenuAction(actionId, payload) {
  const params = payload || {};

  if (Object.prototype.hasOwnProperty.call(MENU_MODEL_KIND, actionId)) {
    const modelKind = MENU_MODEL_KIND[actionId];
    await bern.cli("misarin.host3d_open_bedrock_card", {
      model_kind: modelKind,
      import_json_path: "",
    });
    return { ok: true, model_kind: modelKind };
  }

  if (actionId === "import_model") {
    const importPath = String(params.path || params.import_json_path || "").trim();
    if (!importPath) {
      return { ok: false, cancelled: true };
    }
    await bern.cli("misarin.host3d_open_bedrock_card", {
      model_kind: "Custom",
      import_json_path: importPath,
    });
    return { ok: true, model_kind: "Custom", path: importPath };
  }

  return { ok: false, error: `Unknown menu action: ${actionId}` };
}

/**
 * Triggered by header action buttons inside a Minecraft 3D floating card.
 * @param {string} cardId
 * @param {string} actionId
 * @param {Record<string, unknown>} [payload]
 */
async function onCardAction(cardId, actionId, payload) {
  const targetCardId = String(cardId || "");
  const params = payload || {};

  switch (actionId) {
    case "actions": {
      await bern.cli("misarin.host3d_bedrock_card_open_actions", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    case "refresh_texture": {
      await bern.cli("misarin.host3d_bedrock_card_refresh_texture", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    case "reset_camera": {
      await bern.cli("misarin.host3d_bedrock_card_reset_camera", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    case "bake": {
      await bern.cli("misarin.host3d_bedrock_card_open_bake", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    case "toggle_six_view": {
      await bern.cli("misarin.host3d_bedrock_card_toggle_six_view", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    case "close": {
      await bern.cli("misarin.plugin_close_floating_card", {
        card_id: targetCardId,
      });
      return { ok: true };
    }

    default:
      return {
        ok: false,
        error: `Unknown card action: ${actionId}`,
        payload: params,
      };
  }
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
    case "insert_to_canvas": {
      await bern.cli("misarin.host3d_bedrock_bake_insert_to_canvas", {});
      return { ok: true, modal_id: modalId };
    }

    case "export_png": {
      const outputPath = String(params.output_path || "").trim();
      if (!outputPath) {
        return { ok: false, cancelled: true };
      }
      await bern.cli("misarin.export_bedrock_bake_png", {
        output_path: outputPath,
      });
      return { ok: true, output_path: outputPath };
    }

    case "select_animation": {
      await bern.cli("misarin.host3d_bedrock_actions_select", {
        animation_name: String(params.animation_name || ""),
      });
      return { ok: true };
    }

    case "close": {
      await bern.cli("misarin.close_dialog", {});
      return { ok: true };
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
