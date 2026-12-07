//! Controle conectado (pela lista de dispositivos do Windows) e as escolhas da tela Controles.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Playstation,
    Xbox,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Controller {
    pub tipo: Tipo,
    pub nome: String,
}

/// Ícones dos botões no jogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Icones {
    /// PlayStation quando houver um controle PlayStation conectado; senão o padrão da build.
    #[default]
    Automatico,
    Playstation,
    Xbox,
    /// Ícones de teclado e mouse (só o ReVictory tem).
    Teclado,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Controles {
    #[serde(default)]
    pub icones: Icones,
    /// Sensibilidade do mouse em % do padrão da build (50 a 200).
    #[serde(default = "cem")]
    pub sens_mouse: u16,
}

fn cem() -> u16 {
    100
}

impl Default for Controles {
    fn default() -> Self {
        Controles { icones: Icones::Automatico, sens_mouse: 100 }
    }
}

/// O que vai para a build ao jogar (None = deixa o padrão da build).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Escolha {
    pub prompts: Option<&'static str>,
    pub mouse_sens: Option<f32>,
}

/// Sensibilidade padrão do larp (e das builds baseadas nele), em radianos por contagem.
pub const SENS_PADRAO: f32 = 0.0015;

pub fn escolha(c: &Controles, conectado: Option<Tipo>) -> Escolha {
    let prompts = match c.icones {
        Icones::Playstation => Some("playstation"),
        Icones::Xbox => Some("xbox"),
        Icones::Teclado => Some("keys"),
        Icones::Automatico => (conectado == Some(Tipo::Playstation)).then_some("playstation"),
    };
    let pct = c.sens_mouse.clamp(50, 200);
    let mouse_sens = (pct != 100).then(|| (SENS_PADRAO * f32::from(pct) / 100.0 * 1e6).round() / 1e6);
    Escolha { prompts, mouse_sens }
}

/// Lê a saída de `Get-PnpDevice -PresentOnly | % InstanceId` (um id por linha). PlayStation
/// tem preferência (o Parsec cria um controle virtual de Xbox 360).
pub fn parse_pnp(ids: &str) -> Option<Controller> {
    let pid = |up: &str| up.split("PID").nth(1).map(|r| r.trim_start_matches(['_', '&']).chars().take(4).collect::<String>());
    let mut xbox = None;
    for line in ids.lines() {
        let up = line.trim().to_ascii_uppercase();
        if up.contains("VID_054C") || up.contains("VID&0002054C") {
            let nome = match pid(&up).as_deref() {
                Some("0CE6") => "DualSense",
                Some("0DF2") => "DualSense Edge",
                Some("05C4" | "09CC") => "DualShock 4",
                _ => "Controle PlayStation",
            };
            return Some(Controller { tipo: Tipo::Playstation, nome: nome.into() });
        }
        // Microsoft também faz mouse e teclado: só conta o que é gamepad (XInput "IG_" ou PIDs de Xbox).
        let ms = up.contains("VID_045E") || up.contains("VID&0002045E");
        let pad = up.contains("&IG_")
            || matches!(pid(&up).as_deref(), Some("028E" | "02D1" | "02DD" | "02EA" | "0B12" | "0B13" | "0B20" | "02E0" | "0B00"));
        if ms && pad {
            xbox = Some(Controller { tipo: Tipo::Xbox, nome: "Controle Xbox".into() });
        }
    }
    xbox
}

/// Consulta o Windows (uma vez por chamada, ~1 s). Sem PowerShell ou sem controle: None.
pub fn detect() -> Option<Controller> {
    let mut cmd = crate::launch::system_cmd("powershell.exe");
    cmd.args(["-NoProfile", "-Command", "Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | ForEach-Object InstanceId"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    parse_pnp(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_icons() {
        let c = Controles { icones: Icones::Teclado, sens_mouse: 100 };
        assert_eq!(escolha(&c, Some(Tipo::Playstation)).prompts, Some("keys"));
    }

    const DUALSENSE_USB: &str = r"HID\VID_054C&PID_0CE6&MI_03\7&1A2B&0&0000";
    const DUALSENSE_BT: &str = r"HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0CE6\9&2F&0&0000";
    const DS4: &str = r"USB\VID_054C&PID_09CC\5&1&0&1";
    const X360: &str = r"HID\VID_045E&PID_028E&IG_00\8&859F50C&0&0000";
    const MS_MOUSE: &str = r"HID\VID_045E&PID_07B2&MI_01\7&3&0&0000";

    #[test]
    fn detects_playstation_and_prefers_it() {
        assert_eq!(parse_pnp(DUALSENSE_USB), Some(Controller { tipo: Tipo::Playstation, nome: "DualSense".into() }));
        assert_eq!(parse_pnp(DUALSENSE_BT).map(|c| c.nome), Some("DualSense".into()));
        assert_eq!(parse_pnp(DS4).map(|c| c.nome), Some("DualShock 4".into()));
        let both = format!("{X360}\r\n{DUALSENSE_BT}\r\n");
        assert_eq!(parse_pnp(&both).map(|c| c.tipo), Some(Tipo::Playstation));
    }

    #[test]
    fn detects_xbox_but_not_microsoft_mouse() {
        assert_eq!(parse_pnp(X360), Some(Controller { tipo: Tipo::Xbox, nome: "Controle Xbox".into() }));
        assert_eq!(parse_pnp(MS_MOUSE), None);
        assert_eq!(parse_pnp(""), None);
    }

    #[test]
    fn choice_follows_setting_and_controller() {
        let auto = Controles::default();
        assert_eq!(escolha(&auto, Some(Tipo::Playstation)).prompts, Some("playstation"));
        assert_eq!(escolha(&auto, Some(Tipo::Xbox)).prompts, None);
        assert_eq!(escolha(&auto, None), Escolha::default());
        let xbox = Controles { icones: Icones::Xbox, sens_mouse: 200 };
        let e = escolha(&xbox, Some(Tipo::Playstation));
        assert_eq!(e.prompts, Some("xbox"));
        assert_eq!(e.mouse_sens, Some(0.003));
        assert_eq!(escolha(&Controles { icones: Icones::Playstation, sens_mouse: 100 }, None).prompts, Some("playstation"));
    }

    #[test]
    fn config_without_controls_loads_defaults() {
        let c: Controles = serde_json::from_str("{}").unwrap();
        assert_eq!(c, Controles::default());
    }
}
