// MisaRin2 Plugin: 二次元人偶与打光参考 (anime-pose-3d)
// 通过宿主扩展的 host3d_anime_pose_* 原语驱动零拷贝 3D 视口预览、固定姿势、预设打光与画布烘焙。

const PLUGIN_ID = "anime-pose-3d";

async function onMenuAction(actionId, _payload) {
  if (actionId === "open_floating_card") {
    return await bern.cli("misarin.host3d_open_anime_pose_card", {});
  }
  return await bern.cli("misarin.host3d_open_anime_pose_studio", {});
}

async function onCardAction(cardId, actionId, _payload) {
  switch (actionId) {
    case "studio":
      return await bern.cli("misarin.host3d_anime_pose_card_open_studio", {
        card_id: cardId,
      });
    case "next_pose":
      return await bern.cli("misarin.host3d_anime_pose_card_next_pose", {
        card_id: cardId,
      });
    case "reset_camera":
      return await bern.cli("misarin.host3d_anime_pose_card_reset_camera", {
        card_id: cardId,
      });
    case "bake":
      return await bern.cli("misarin.host3d_anime_pose_bake_insert_to_canvas", {});
    case "close":
      return await bern.cli("misarin.plugin_close_floating_card", {
        card_id: cardId,
      });
    default:
      return { ok: false, error: `Unknown card action: ${actionId}` };
  }
}

async function onModalAction(_modalId, actionId, payload) {
  switch (actionId) {
    case "insert_to_canvas":
      return await bern.cli("misarin.host3d_anime_pose_bake_insert_to_canvas", {});
    case "export_png":
      return await bern.cli("misarin.host3d_anime_pose_export_png", {
        path: (payload && payload.path) || "",
      });
    case "set_pose":
      return await bern.cli("misarin.host3d_anime_pose_set_pose", {
        pose_id: (payload && payload.pose_id) || "stand_natural",
      });
    case "set_hand_preset":
      return await bern.cli("misarin.host3d_anime_pose_set_hand_preset", {
        side: (payload && payload.side) || "both",
        preset_id: (payload && payload.preset_id) || "relax",
      });
    case "set_hand_fingers":
      return await bern.cli("misarin.host3d_anime_pose_set_hand_fingers", payload || {});
    case "set_bust_preset":
      return await bern.cli("misarin.host3d_anime_pose_set_bust_preset", {
        preset_id: (payload && payload.preset_id) || "standard",
      });
    case "set_bust_params":
      return await bern.cli("misarin.host3d_anime_pose_set_bust_params", payload || {});
    case "set_body_morph":
      return await bern.cli("misarin.host3d_anime_pose_set_body_morph", payload || {});
    case "reset_body_shape":
      return await bern.cli("misarin.host3d_anime_pose_reset_body_shape", {});
    case "set_camera_preset":
      return await bern.cli("misarin.host3d_anime_pose_set_camera_preset", {
        preset: (payload && payload.preset) || "front_full",
      });
    case "set_lighting_preset":
      return await bern.cli("misarin.host3d_anime_pose_set_lighting_preset", {
        preset: (payload && payload.preset) || "sun",
      });
    case "close":
      return await bern.cli("misarin.close_dialog", {});
    default:
      return { ok: false, error: `Unknown modal action: ${actionId}` };
  }
}

globalThis.__misarinPlugins = globalThis.__misarinPlugins || {};
globalThis.__misarinPlugins[PLUGIN_ID] = {
  onMenuAction,
  onCardAction,
  onModalAction,
};
