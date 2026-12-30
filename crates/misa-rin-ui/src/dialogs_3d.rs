//! 3D Studio modals powered by the shared cross-platform interactive `viewport_3d_host`:
//! - `cube3d_text_modal`: Cube 3D Art Text Studio
//! - `bedrock_bake_modal`: Minecraft Bedrock 3D Photography Bake Studio

pub mod bedrock_bake;
pub mod cube3d_text;

pub use bedrock_bake::*;
pub use cube3d_text::*;
