//! 二次元人偶与打光参考工作台（`DialogKind::AnimePoseStudio`）。
//!
//! 极简画师向界面（无 6×7 特训网格与手雕干扰）：
//! - 左侧：实时零拷贝 3D 视口（拖拽旋转、滚轮缩放、双击复位）+ 常用摄影机角度切换条；
//! - 右侧：三栏工作台（姿势与镜头 / 打光环境（含太阳时间等环境参数）/ 烘焙输出）；
//! - 底部：导出 PNG 与一键烘焙至画布图层。

pub mod body_hands_panel;
pub mod pose_camera_panel;
pub mod studio_modal;

pub use body_hands_panel::*;
pub use pose_camera_panel::*;
pub use studio_modal::*;
