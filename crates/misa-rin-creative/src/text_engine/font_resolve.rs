use std::collections::HashMap;
use std::sync::Arc;
use swash::FontRef;
use swash::scale::ScaleContext;

use super::TextEngine;
use super::font_db::{
    CachedFace, PREFERRED_CJK_FAMILIES, PREFERRED_LATIN_FAMILIES, shared_system_font_db,
};
use super::layout::is_cjk_or_fullwidth;

impl TextEngine {
    /// 使用系统字体库初始化文本引擎。
    pub fn new_with_system_fonts() -> Self {
        let db = shared_system_font_db();
        let mut engine = Self {
            db,
            face_cache: HashMap::new(),
            preferred_cjk_ids: Vec::new(),
            preferred_latin_ids: Vec::new(),
            all_face_ids: Vec::new(),
            scale_ctx: ScaleContext::new(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            apple_ct: super::apple_ct::AppleCtCache::default(),
        };
        engine.rebuild_fallback_lists();
        engine
    }

    /// 创建空字体库实例（配合 `add_font_bytes` 手动注册自定义字体）。
    pub fn new_empty() -> Self {
        Self {
            db: Arc::new(fontdb::Database::new()),
            face_cache: HashMap::new(),
            preferred_cjk_ids: Vec::new(),
            preferred_latin_ids: Vec::new(),
            all_face_ids: Vec::new(),
            scale_ctx: ScaleContext::new(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            apple_ct: super::apple_ct::AppleCtCache::default(),
        }
    }

    /// 注册内存字体数据（`.ttf` / `.otf` / `.ttc`）。
    pub fn add_font_bytes(&mut self, bytes: Vec<u8>) {
        self.add_font_batch([bytes]);
    }

    /// 按给定顺序注册多份内存字体，仅重建一次回退列表。空批次继续共享系统字体库。
    pub fn add_font_batch(&mut self, fonts: impl IntoIterator<Item = Vec<u8>>) {
        let mut fonts = fonts.into_iter();
        let Some(first) = fonts.next() else {
            return;
        };
        let db = Arc::make_mut(&mut self.db);
        db.load_font_data(first);
        for bytes in fonts {
            db.load_font_data(bytes);
        }
        self.rebuild_fallback_lists();
    }

    /// 按磁盘路径批量注册字体文件（零整文件内存拷贝，并保留路径供 Apple CoreText 直接读取 `hvgl` 字体）。
    #[cfg(not(target_family = "wasm"))]
    pub fn add_font_files(&mut self, paths: impl IntoIterator<Item = std::path::PathBuf>) {
        let mut paths = paths.into_iter();
        let Some(first) = paths.next() else {
            return;
        };
        let db = Arc::make_mut(&mut self.db);
        let before = db.faces().count();
        let _ = db.load_font_file(&first);
        for path in paths {
            let _ = db.load_font_file(&path);
        }
        if db.faces().count() != before {
            self.rebuild_fallback_lists();
        }
    }

    /// 列出已加载的去重字体家族名称。
    pub fn available_families(&self) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        for face in self.db.faces() {
            for (name, _) in &face.families {
                if !name.trim().is_empty() {
                    seen.insert(name.clone());
                }
            }
        }
        seen.into_iter().collect()
    }

    /// 返回最匹配当前操作系统与语言区域（`zh-Hans` / `zh-Hant` / `ja` / `ko` / `en`）的系统 UI 字体家族名。
    /// 直接命中系统默认无衬线界面字体，避免回退时出现中英文字体混排错位或错误地区字形。
    pub fn system_ui_font_family(&self, locale: &str) -> String {
        let loc = locale.trim().to_ascii_lowercase();
        let is_zh_hant = loc.starts_with("zh-hant")
            || loc.starts_with("zh-tw")
            || loc.starts_with("zh-hk")
            || loc.starts_with("zh-mo");
        let is_zh_hans = loc.starts_with("zh") && !is_zh_hant;
        let is_ja = loc.starts_with("ja");
        let is_ko = loc.starts_with("ko");

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "PingFang TC",
                "PingFang HK",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else if is_zh_hans {
            &[
                "PingFang SC",
                "Hiragino Sans GB",
                "Hiragino Sans",
                "STHeiti",
                ".SF NS",
                ".SFUI",
                "System Font",
            ]
        } else if is_ja {
            &[
                "Hiragino Sans",
                "Hiragino Kaku Gothic ProN",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else if is_ko {
            &[
                "Apple SD Gothic Neo",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else {
            &[
                ".SF NS",
                "System Font",
                ".SFUI",
                "SF Pro Text",
                "PingFang SC",
                "Helvetica Neue",
            ]
        };

        #[cfg(target_os = "windows")]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "Microsoft JhengHei UI",
                "Microsoft JhengHei",
                "Microsoft YaHei UI",
                "Segoe UI",
            ]
        } else if is_zh_hans {
            &[
                "Microsoft YaHei UI",
                "Microsoft YaHei",
                "Segoe UI",
                "SimHei",
            ]
        } else if is_ja {
            &["Yu Gothic UI", "Meiryo UI", "Meiryo", "Segoe UI"]
        } else if is_ko {
            &["Malgun Gothic", "Segoe UI"]
        } else {
            &["Segoe UI", "Microsoft YaHei UI", "Arial"]
        };

        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "Noto Sans CJK TC",
                "Noto Sans TC",
                "Source Han Sans TC",
                "Noto Sans CJK SC",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_zh_hans {
            &[
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "Source Han Sans SC",
                "WenQuanYi Micro Hei",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_ja {
            &[
                "Noto Sans CJK JP",
                "Noto Sans JP",
                "Source Han Sans JP",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_ko {
            &[
                "Noto Sans CJK KR",
                "Noto Sans KR",
                "Source Han Sans KR",
                "Roboto",
                "Noto Sans",
            ]
        } else {
            &[
                "Roboto",
                "Inter",
                "Cantarell",
                "Ubuntu",
                "Noto Sans",
                "DejaVu Sans",
                "Liberation Sans",
            ]
        };

        for &family in candidates {
            if self.query_family(family).is_some() {
                return family.to_string();
            }
        }
        String::new()
    }

    fn rebuild_fallback_lists(&mut self) {
        self.preferred_cjk_ids.clear();
        self.preferred_latin_ids.clear();
        self.all_face_ids.clear();

        for &family in PREFERRED_CJK_FAMILIES {
            if let Some(id) = self.query_family(family) {
                if !self.preferred_cjk_ids.contains(&id) {
                    self.preferred_cjk_ids.push(id);
                }
            }
        }
        for &family in PREFERRED_LATIN_FAMILIES {
            if let Some(id) = self.query_family(family) {
                if !self.preferred_latin_ids.contains(&id) {
                    self.preferred_latin_ids.push(id);
                }
            }
        }
        // A face ID is unique. Keep regular faces first in two stable,
        // linear passes without searching the growing output vector.
        for regular in [true, false] {
            for face in self.db.faces() {
                let normal =
                    face.style == fontdb::Style::Normal && face.weight == fontdb::Weight::NORMAL;
                if normal == regular {
                    self.all_face_ids.push(face.id);
                }
            }
        }
    }

    pub(super) fn face_style_flags(&self, id: fontdb::ID) -> (bool, bool) {
        let Some(face) = self.db.face(id) else {
            return (false, false);
        };
        let has_bold = face.weight.0 >= 600;
        let has_italic = matches!(face.style, fontdb::Style::Italic | fontdb::Style::Oblique);
        (has_bold, has_italic)
    }

    fn query_family(&self, family: &str) -> Option<fontdb::ID> {
        self.query_family_styled(family, false, false)
            .map(|(id, _, _)| id)
    }

    /// 优先匹配带有真实粗体/斜体的字体面，返回 `(face_id, has_bold, has_italic)`。
    pub(super) fn query_family_styled(
        &self,
        family: &str,
        bold: bool,
        italic: bool,
    ) -> Option<(fontdb::ID, bool, bool)> {
        let trimmed = family.trim();
        if trimmed.is_empty() {
            return None;
        }
        let desired_weight = if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        };
        let desired_style = if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        };

        let query = fontdb::Query {
            families: &[fontdb::Family::Name(trimmed)],
            weight: desired_weight,
            stretch: fontdb::Stretch::Normal,
            style: desired_style,
        };
        let mut matched = self.db.query(&query);

        // 若请求斜体但 Italic 未命中真实斜体，额外尝试 Oblique
        if italic {
            let needs_oblique = matched
                .map(|id| !self.face_style_flags(id).1)
                .unwrap_or(true);
            if needs_oblique {
                let oblique_query = fontdb::Query {
                    families: &[fontdb::Family::Name(trimmed)],
                    weight: desired_weight,
                    stretch: fontdb::Stretch::Normal,
                    style: fontdb::Style::Oblique,
                };
                if let Some(ob_id) = self.db.query(&oblique_query) {
                    let (ob_bold, ob_italic) = self.face_style_flags(ob_id);
                    if ob_italic {
                        let cur_bold = matched
                            .map(|id| self.face_style_flags(id).0)
                            .unwrap_or(false);
                        if !bold || ob_bold || !cur_bold {
                            matched = Some(ob_id);
                        }
                    }
                }
            }
        }

        if let Some(id) = matched {
            let (has_bold, has_italic) = self.face_style_flags(id);
            return Some((id, has_bold, has_italic));
        }

        // 大小写不敏感匹配并按粗体/斜体贴合度择优
        let lower = trimmed.to_lowercase();
        let mut best: Option<(i32, fontdb::ID, bool, bool)> = None;
        for face in self.db.faces() {
            if !face
                .families
                .iter()
                .any(|(name, _)| name.to_lowercase() == lower)
            {
                continue;
            }
            let has_bold = face.weight.0 >= 600;
            let has_italic = matches!(face.style, fontdb::Style::Italic | fontdb::Style::Oblique);
            let mut score = 0i32;
            if has_bold == bold {
                score += 4000;
            }
            if has_italic == italic {
                score += 4000;
            }
            if face.stretch == fontdb::Stretch::Normal {
                score += 200;
            }
            score -= (face.weight.0 as i32 - desired_weight.0 as i32).abs();
            if best.map(|(s, _, _, _)| score > s).unwrap_or(true) {
                best = Some((score, face.id, has_bold, has_italic));
            }
        }
        best.map(|(_, id, hb, hi)| (id, hb, hi))
    }

    pub(super) fn load_face_data(&mut self, id: fontdb::ID) -> Option<CachedFace> {
        if let Some(cached) = self.face_cache.get(&id) {
            return Some(cached.clone());
        }
        let (data, index) = self
            .db
            .with_face_data(id, |bytes, index| (Arc::new(bytes.to_vec()), index))?;
        let has_swash_outlines = FontRef::from_index(&data, index as usize)
            .map(|font| self.scale_ctx.builder(font).build().has_outlines())
            .unwrap_or(false);
        let loaded = CachedFace {
            data,
            index,
            has_swash_outlines,
        };
        self.face_cache.insert(id, loaded.clone());
        Some(loaded)
    }

    fn is_last_resort_face(&self, id: fontdb::ID) -> bool {
        let Some(face) = self.db.face(id) else {
            return false;
        };
        face.families.iter().any(|(name, _)| {
            let trimmed = name.trim();
            trimmed.eq_ignore_ascii_case("LastResort")
                || trimmed.eq_ignore_ascii_case("Last Resort")
        })
    }

    fn try_face_glyph(&mut self, id: fontdb::ID, ch: char) -> Option<(fontdb::ID, u16)> {
        let cached = self.load_face_data(id)?;
        if cached.has_swash_outlines {
            let font = FontRef::from_index(&cached.data, cached.index as usize)?;
            let gid = font.charmap().map(ch);
            return if gid != 0 { Some((id, gid)) } else { None };
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            if !self.apple_ct.can_rasterize_face(&self.db, id, &cached.data) {
                return None;
            }
            let gid = self.apple_ct.has_char(&self.db, id, &cached.data, ch)?;
            Some((id, gid))
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            let _ = ch;
            None
        }
    }

    /// 尝试为回退字体寻找同家族中匹配的真粗体/真斜体面，否则保留原面并标记合成标志。
    fn upgrade_face_style_for_char(
        &mut self,
        base_id: fontdb::ID,
        base_gid: u16,
        ch: char,
        bold: bool,
        italic: bool,
    ) -> (fontdb::ID, u16, bool, bool) {
        let (has_bold, has_italic) = self.face_style_flags(base_id);
        let need_bold = bold && !has_bold;
        let need_italic = italic && !has_italic;
        if !need_bold && !need_italic {
            return (base_id, base_gid, false, false);
        }

        let family_name = self
            .db
            .face(base_id)
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()));
        if let Some(fam) = family_name {
            if let Some((styled_id, shb, shi)) = self.query_family_styled(&fam, bold, italic) {
                if styled_id != base_id {
                    if let Some((fid, gid)) = self.try_face_glyph(styled_id, ch) {
                        return (fid, gid, bold && !shb, italic && !shi);
                    }
                }
            }
        }
        (base_id, base_gid, need_bold, need_italic)
    }

    pub(super) fn resolve_glyph_face_styled(
        &mut self,
        ch: char,
        requested: Option<(fontdb::ID, bool, bool)>,
        bold: bool,
        italic: bool,
    ) -> Option<(
        fontdb::ID,
        u16,
        bool, /*synth_bold*/
        bool, /*synth_italic*/
    )> {
        let requested_id = requested.map(|(id, _, _)| id);
        if let Some((req_id, has_bold, has_italic)) = requested {
            if let Some((fid, gid)) = self.try_face_glyph(req_id, ch) {
                return Some((fid, gid, bold && !has_bold, italic && !has_italic));
            }
        }

        let is_cjk = is_cjk_or_fullwidth(ch);
        let primary_list: Vec<fontdb::ID> = if is_cjk {
            self.preferred_cjk_ids.clone()
        } else {
            self.preferred_latin_ids.clone()
        };
        for id in primary_list {
            if Some(id) == requested_id {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        let secondary_list: Vec<fontdb::ID> = if is_cjk {
            self.preferred_latin_ids.clone()
        } else {
            self.preferred_cjk_ids.clone()
        };
        for id in secondary_list {
            if Some(id) == requested_id {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        // 最后兜底扫描系统字体库中的其余字体（跳过 LastResort，限制扫描前 160 个常规面避免极端耗时）
        let scan_ids: Vec<fontdb::ID> = self.all_face_ids.iter().take(160).copied().collect();
        for id in scan_ids {
            if Some(id) == requested_id || self.is_last_resort_face(id) {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        None
    }

    pub(super) fn primary_metrics(
        &mut self,
        requested_id: Option<fontdb::ID>,
        font_size: f32,
    ) -> (f32, f32) {
        let candidate = requested_id
            .or_else(|| self.preferred_cjk_ids.first().copied())
            .or_else(|| self.preferred_latin_ids.first().copied())
            .or_else(|| self.all_face_ids.first().copied());
        if let Some(id) = candidate {
            if let Some(cached) = self.load_face_data(id) {
                if let Some(font) = FontRef::from_index(&cached.data, cached.index as usize) {
                    let m = font.metrics(&[]).scale(font_size);
                    if m.ascent > 0.0 {
                        return (m.ascent, m.descent.abs());
                    }
                }
            }
        }
        (font_size * 0.82, font_size * 0.18)
    }
}
