//! As escolhas resumidas que o usuário vê (níveis), os perfis de partida e os padrões.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level5 {
    MuitoBaixo,
    Baixo,
    Medio,
    Alto,
    MuitoAlto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Textures {
    Baixo,
    Medio,
    Alto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    P720,
    P936,
    P1080,
    P1440,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsrQuality {
    /// O jogo escolhe (o que testamos: `upscaler_mode = default`).
    Automatico,
    DesempenhoMaximo,
    Desempenho,
    Equilibrado,
    Qualidade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsCap {
    F30,
    F40,
    F60,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Janela,
    TelaCheia,
}

/// Predefinições do próprio Darner (`DARNER_MENU_PRESET`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DarnerPreset {
    /// "Ultra desempenho": Series S, 540p.
    #[default]
    Ultra,
    Low,
    Medium,
    High,
    Veryhigh,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    SeriesS,
    SeriesX,
    /// Só na CNF: Series S com as configurações recomendadas (perfil próprio do F10).
    Pc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSettings {
    pub graficos: Level5,
    pub sombras: Level5,
    pub texturas: Textures,
    pub resolucao: Resolution,
    pub fsr: FsrQuality,
    pub fps: FpsCap,
    pub geracao_quadros: bool,
    pub mostrar_fps: bool,
    pub modo: WindowMode,
    /// Só o Darner usa (botão principal dele).
    #[serde(default)]
    pub predefinicao_darner: DarnerPreset,
}

impl UserSettings {
    /// O nosso melhor resultado testado no larp-amd 4.5.1 (RX 6600, 07/12/2026).
    pub fn nosso_melhor_larp() -> UserSettings {
        UserSettings {
            graficos: Level5::Medio,
            sombras: Level5::Medio,
            texturas: Textures::Alto,
            resolucao: Resolution::P936,
            fsr: FsrQuality::Automatico,
            fps: FpsCap::F30,
            geracao_quadros: true,
            mostrar_fps: false,
            modo: WindowMode::Janela,
            predefinicao_darner: DarnerPreset::Ultra,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_larp_is_our_best() {
        let s = UserSettings::nosso_melhor_larp();
        assert_eq!(s.graficos, Level5::Medio);
        assert_eq!(s.sombras, Level5::Medio);
        assert_eq!(s.texturas, Textures::Alto);
        assert_eq!(s.resolucao, Resolution::P936);
        assert_eq!(s.fsr, FsrQuality::Automatico);
        assert_eq!(s.fps, FpsCap::F30);
        assert!(s.geracao_quadros);
        assert!(!s.mostrar_fps);
        assert_eq!(s.modo, WindowMode::Janela);
    }

    #[test]
    fn settings_without_darner_field_load() {
        let mut v = serde_json::to_value(UserSettings::nosso_melhor_larp()).unwrap();
        v.as_object_mut().unwrap().remove("predefinicao_darner");
        let s: UserSettings = serde_json::from_value(v).unwrap();
        assert_eq!(s.predefinicao_darner, DarnerPreset::Ultra);
        assert_eq!(serde_json::to_string(&DarnerPreset::Veryhigh).unwrap(), "\"veryhigh\"");
    }

    #[test]
    fn levels_serialize_as_snake_case() {
        assert_eq!(serde_json::to_string(&Level5::MuitoBaixo).unwrap(), "\"muito_baixo\"");
        assert_eq!(serde_json::to_string(&Preset::SeriesS).unwrap(), "\"series_s\"");
    }
}
