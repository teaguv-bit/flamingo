//! A linha "RX 6600 · Ryzen 5 5500 · 24 GB · Controle: DualSense ✓" da barra lateral.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Vendor {
    Amd,
    Nvidia,
    Intel,
    Outro,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SystemInfo {
    pub gpu: String,
    pub gpu_vendor: Vendor,
    pub cpu: String,
    pub ram_gb: u32,
    pub controle: Option<String>,
}

/// O que o script do PowerShell devolve (um JSON).
#[derive(Debug, Deserialize)]
struct Raw {
    #[serde(default)]
    gpus: Vec<String>,
    #[serde(default)]
    cpu: String,
    #[serde(default)]
    ram_bytes: u64,
    #[serde(default)]
    devices: Vec<String>,
}

/// Uma chamada só, para ser rápida: placas, processador, RAM e IDs de dispositivos presentes.
const SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$o=[ordered]@{
 gpus=@(Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name })
 cpu=(Get-CimInstance Win32_Processor | Select-Object -First 1).Name
 ram_bytes=[uint64](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
 devices=@(Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match 'VID_054C|VID_045E' } | ForEach-Object { $_.InstanceId })
}
$o | ConvertTo-Json -Compress
"#;

pub fn detect() -> SystemInfo {
    let mut cmd = crate::launch::system_cmd("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let json = cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    parse(&json)
}

pub fn parse(json: &str) -> SystemInfo {
    let raw: Raw = serde_json::from_str(json.trim())
        .unwrap_or(Raw { gpus: vec![], cpu: String::new(), ram_bytes: 0, devices: vec![] });
    let gpu = raw
        .gpus
        .iter()
        .map(|g| g.trim())
        .find(|g| !["Basic", "Virtual", "Remote", "Parsec"].iter().any(|skip| g.contains(skip)))
        .unwrap_or("")
        .to_owned();
    let lower = gpu.to_lowercase();
    let gpu_vendor = if lower.contains("amd") || lower.contains("radeon") {
        Vendor::Amd
    } else if lower.contains("nvidia") || lower.contains("geforce") {
        Vendor::Nvidia
    } else if lower.contains("intel") {
        Vendor::Intel
    } else {
        Vendor::Outro
    };
    let has = |id: &str| raw.devices.iter().any(|d| d.to_uppercase().contains(id));
    let controle = if has("VID_054C&PID_0CE6") || has("VID_054C&PID_0DF2") {
        Some("DualSense".to_owned())
    } else if has("VID_045E") {
        Some("Controle Xbox".to_owned())
    } else {
        None
    };
    SystemInfo {
        gpu,
        gpu_vendor,
        cpu: raw.cpu.trim().to_owned(),
        ram_gb: (raw.ram_bytes as f64 / (1u64 << 30) as f64).round() as u32,
        controle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = r#"{"gpus":["Parsec Virtual Display Adapter","AMD Radeon RX 6600"],"cpu":"AMD Ryzen 5 5500                               ","ram_bytes":25769803776,"devices":[]}"#;

    #[test]
    fn parses_owner_pc() {
        let s = parse(OWNER);
        assert_eq!(s.gpu, "AMD Radeon RX 6600");
        assert_eq!(s.gpu_vendor, Vendor::Amd);
        assert_eq!(s.cpu, "AMD Ryzen 5 5500");
        assert_eq!(s.ram_gb, 24);
        assert_eq!(s.controle, None);
    }

    #[test]
    fn skips_parsec_adapter() {
        let s = parse(r#"{"gpus":["Parsec Virtual Display Adapter","Microsoft Basic Display Adapter"],"cpu":"x","ram_bytes":0,"devices":[]}"#);
        assert_eq!(s.gpu_vendor, Vendor::Outro);
        assert_eq!(s.gpu, "");
    }

    #[test]
    fn dualsense_detected() {
        let s = parse(r#"{"gpus":["AMD Radeon RX 7600"],"cpu":"x","ram_bytes":17179869184,"devices":["HID\\VID_054C&PID_0CE6&MI_03\\7&1"]}"#);
        assert_eq!(s.controle.as_deref(), Some("DualSense"));
        assert_eq!(s.ram_gb, 16);
    }

    #[test]
    fn nvidia_and_xbox() {
        let s = parse(r#"{"gpus":["NVIDIA GeForce RTX 4060"],"cpu":"x","ram_bytes":0,"devices":["USB\\VID_045E&PID_0B12\\1"]}"#);
        assert_eq!(s.gpu_vendor, Vendor::Nvidia);
        assert_eq!(s.controle.as_deref(), Some("Controle Xbox"));
    }

    #[test]
    fn garbage_gives_unknown() {
        let s = parse("not json");
        assert_eq!(s.gpu_vendor, Vendor::Outro);
        assert_eq!(s.ram_gb, 0);
    }
}
