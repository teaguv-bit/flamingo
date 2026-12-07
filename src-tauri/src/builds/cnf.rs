//! CNF oficial, canal AMD (larpcity/larp, antes gamingwithhomie/larp): mesmo formato do larp
//! (`bin\launch.ps1`), mas o `options.ini` dela só aceita `frame_rate` e `stream_budget`.
//! Experimental: só Series S e Series X, de fábrica.

use super::larp::{self, Writes};
use crate::model::{Preset, UserSettings};

pub const AVISO: &str = "Experimental: nos nossos testes ela não chegou ao mundo na RX 6600.";
pub const SO_CONSOLE: &str = "Essa build só tem Series S e Series X.";

/// Series S/X de fábrica: só o modo de janela muda.
pub fn plan_writes(_preset: Preset, s: &UserSettings) -> Writes {
    Writes {
        // options.ini fica como a build veio (60 fps): o launch.ps1 dela só aceita 30, 40 ou 60.
        options: vec![],
        settings: larp::plan_writes(Preset::SeriesX, s).settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::WindowMode;

    #[test]
    fn only_whitelisted_options_and_factory_settings() {
        let mut s = UserSettings::nosso_melhor_larp();
        let w = plan_writes(Preset::SeriesS, &s);
        // O options.ini da CNF fica como veio: o launch.ps1 dela recusa "default" (só 30, 40 ou 60).
        assert!(w.options.is_empty());
        assert_eq!(w.setting("resolution"), Some("default"));
        assert_eq!(w.setting("frame_generation"), Some("default"));
        assert_eq!(w.setting("borderless"), Some("default"));
        s.modo = WindowMode::TelaCheia;
        assert_eq!(plan_writes(Preset::SeriesX, &s).setting("borderless"), Some("on"));
    }
}
