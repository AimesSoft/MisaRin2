// MisaRin2 Plugin: 3D 人头绘制参考 (anime-head-3d)
// 通过宿主通用 3D 图层原语 `misarin.scene3d_insert_layer_from_plugin` 将人头模型插入主画布 3D 图层。

const PLUGIN_ID = "anime-head-3d";

async function onMenuAction(actionId, _payload) {
  switch (actionId) {
    case "insert_classic_head_layer":
      return await bern.cli("misarin.scene3d_insert_layer_from_plugin", {
        plugin_id: PLUGIN_ID,
        asset_rel_path: "assets/anime_female_head.glb",
        meta_rel_path: "assets/anime_female_head_meta.json",
        layer_name: "3D 人头（经典视角形变）",
      });
    case "insert_head_layer":
    case "insert_head_reference":
    default:
      return await bern.cli("misarin.scene3d_insert_layer_from_plugin", {
        plugin_id: PLUGIN_ID,
        asset_rel_path: "assets/cleanroom_head_v2.glb",
        meta_rel_path: "assets/cleanroom_head_v2_meta.json",
        layer_name: "3D 人头",
      });
  }
}

globalThis.__misarinPlugins = globalThis.__misarinPlugins || {};
globalThis.__misarinPlugins[PLUGIN_ID] = {
  onMenuAction,
};
