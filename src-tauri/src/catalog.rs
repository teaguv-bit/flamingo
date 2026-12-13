//! As builds que o Flamingo sabe instalar: de onde vêm e qual arquivo da release baixar.

use crate::github::{Asset, Release};

pub struct BuildSource {
    pub id: &'static str,
    pub nome: &'static str,
    pub repo: &'static str,
    /// Aceita releases marcadas como pré-lançamento (o CNF AMD só sai assim).
    pub prerelease: bool,
    pub asset: fn(&str) -> bool,
    pub kind: crate::builds::Kind,
}

pub const LARP_AMD: BuildSource = BuildSource {
    id: "larp-amd",
    nome: "larp-amd",
    repo: "iceboerg00/larp-amd",
    prerelease: false,
    // larp-amd-fix-4.5.1.zip (até 4.5.1) ou larp-amd-4.6.zip (desde 4.6)
    asset: |n| n.starts_with("larp-amd-") && n.ends_with(".zip"),
    kind: crate::builds::Kind::Larp,
};

pub const REVICTORY: BuildSource = BuildSource {
    id: "revictory",
    nome: "ReVictory",
    repo: "VGLALALA/ReVictory-RDNA3",
    prerelease: false,
    // Só o programa; o Setup.zip traz um assistente.
    asset: |n| n == crate::builds::revictory::EXE,
    kind: crate::builds::Kind::Revictory,
};

pub const CNF: BuildSource = BuildSource {
    id: "cnf",
    nome: "CNF",
    // O repositório antigo (gamingwithhomie/larp) redireciona para cá.
    repo: "larpcity/larp",
    prerelease: true,
    // Até a 1.2.x a AMD só saía como pré-lançamento; desde a 1.3.0 sai na normal. As -rc são testes.
    asset: |n| n.ends_with("-windows-amd-FULL.zip") && !n.contains("-rc."),
    kind: crate::builds::Kind::Cnf,
};

/// A última versão de teste (-rc) da CNF, numa pasta e num item só dela: a CNF normal não muda.
pub const CNF_TESTE: BuildSource = BuildSource {
    id: "cnf-teste",
    nome: "CNF (versão de teste)",
    repo: "larpcity/larp",
    prerelease: true,
    asset: |n| n.ends_with("-windows-amd-FULL.zip") && n.contains("-rc."),
    kind: crate::builds::Kind::Cnf,
};

pub const DARNER: BuildSource = BuildSource {
    id: "darner",
    nome: "Darner",
    repo: "tyr0nsur/Darner",
    prerelease: false,
    // Só o darner.exe (as versões de teste vêm com outro nome).
    asset: |n| n == crate::builds::darner::EXE,
    kind: crate::builds::Kind::Darner,
};

pub const BOGDY: BuildSource = BuildSource {
    id: "bogdy",
    nome: "Victory Bogdy",
    repo: "ByBogdy/victory-bogdy",
    prerelease: false,
    // victory-bogdy-v1.3.0-windows-x64-znver2.zip (as releases launcher-v* só trazem o launcher dele).
    asset: |n| n.starts_with("victory-bogdy-") && n.ends_with(".zip"),
    kind: crate::builds::Kind::Bogdy,
};

pub const CLANCY: BuildSource = BuildSource {
    id: "clancy",
    nome: "Clancy",
    repo: "ka1qux/clancy-larp",
    prerelease: false,
    // Clancy-1.8.3.zip (o -linux.zip é do Linux; os .sha256 são só a conferência).
    asset: |n| n.starts_with("Clancy-") && n.ends_with(".zip") && !n.contains("-linux"),
    kind: crate::builds::Kind::Clancy,
};

pub const MINIXS: BuildSource = BuildSource {
    id: "minixs",
    nome: "MiniXS",
    repo: "Androtim/MiniXS",
    // Só as versões normais: as -rc saem várias por dia.
    prerelease: false,
    asset: |n| n == crate::builds::minixs::EXE,
    kind: crate::builds::Kind::MiniXs,
};

pub const VODKA: BuildSource = BuildSource {
    id: "vodka",
    nome: "VODKA",
    repo: "skuza-oss/vodka",
    prerelease: false,
    // vodka-win64.zip (o VODKA-Setup.exe é o instalador do launcher dele).
    asset: |n| n.starts_with("vodka-") && n.ends_with(".zip"),
    kind: crate::builds::Kind::Vodka,
};

pub const ALL: &[&BuildSource] = &[&LARP_AMD, &REVICTORY, &CNF, &CNF_TESTE, &DARNER, &BOGDY, &CLANCY, &MINIXS, &VODKA];

pub fn by_id(id: &str) -> Option<&'static BuildSource> {
    ALL.iter().copied().find(|b| b.id == id)
}

/// A release mais nova (a API já lista da mais nova para a mais antiga) com o arquivo da build.
pub fn latest(releases: &[Release], src: &BuildSource) -> Option<(Release, Asset)> {
    releases.iter().filter(|r| src.prerelease || !r.prerelease).find_map(|r| {
        r.assets.iter().find(|a| (src.asset)(&a.name)).map(|a| (r.clone(), a.clone()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::parse_releases;

    #[test]
    fn bogdy_takes_the_game_zip_not_the_launcher() {
        assert!((BOGDY.asset)("victory-bogdy-v1.3.0-windows-x64-znver2.zip"));
        assert!(!(BOGDY.asset)("VIctory-Bogdy-Launcher.exe"));
        assert!(!(BOGDY.asset)("victory-amd.exe"));
        assert!(!(BOGDY.asset)("SHA256SUMS.txt"));
    }

    #[test]
    fn larp_accepts_old_and_new_zip_names() {
        // até 4.5.1: larp-amd-fix-4.5.1.zip; desde 4.6: larp-amd-4.6.zip
        assert!((LARP_AMD.asset)("larp-amd-fix-4.5.1.zip"));
        assert!((LARP_AMD.asset)("larp-amd-4.6.zip"));
        assert!(!(LARP_AMD.asset)("larp-amd-4.6-source.tar.gz"));
        assert!(!(LARP_AMD.asset)("outra-coisa.zip"));
    }

    #[test]
    fn larp_latest_is_451_zip() {
        let r = parse_releases(include_str!("../tests/fixtures/releases-larp-amd.json")).unwrap();
        let (rel, asset) = latest(&r, &LARP_AMD).unwrap();
        assert_eq!(rel.tag, "v2026.12.06-amd-4.5.1");
        assert_eq!(asset.name, "larp-amd-fix-4.5.1.zip");
    }

    #[test]
    fn skips_prerelease_when_not_wanted() {
        let json = r#"[
          {"tag_name":"v9-amd-9.9","prerelease":true,"assets":[{"name":"larp-amd-fix-9.9.zip","size":1,"digest":"sha256:aa","browser_download_url":"https://x"}]},
          {"tag_name":"v8-amd-8.8","prerelease":false,"assets":[{"name":"larp-amd-fix-8.8.zip","size":1,"digest":"sha256:bb","browser_download_url":"https://y"}]}]"#;
        let r = parse_releases(json).unwrap();
        assert_eq!(latest(&r, &LARP_AMD).unwrap().0.tag, "v8-amd-8.8");
    }

    #[test]
    fn cnf_skips_release_candidates() {
        let json = r#"[
          {"tag_name":"v1.3.1-amd-rc.1","prerelease":true,"assets":[{"name":"larp-v1.3.1-amd-rc.1-windows-amd-FULL.zip","size":1,"digest":"sha256:aa","browser_download_url":"https://x"}]},
          {"tag_name":"v1.3.0","prerelease":false,"assets":[{"name":"larp-v1.3.0-windows-FULL.zip","size":1,"digest":"sha256:cc","browser_download_url":"https://z"},{"name":"larp-v1.3.0-amd-windows-amd-FULL.zip","size":1,"digest":"sha256:bb","browser_download_url":"https://y"}]}]"#;
        let r = parse_releases(json).unwrap();
        let (rel, asset) = latest(&r, &CNF).unwrap();
        assert_eq!(rel.tag, "v1.3.0");
        assert_eq!(asset.name, "larp-v1.3.0-amd-windows-amd-FULL.zip");
    }

    #[test]
    fn cnf_teste_takes_only_release_candidates() {
        let json = r#"[
          {"tag_name":"v1.3.1-rc.3","prerelease":true,"assets":[{"name":"larp-v1.3.1-rc.3-windows-FULL.zip","size":1,"digest":"sha256:dd","browser_download_url":"https://w"}]},
          {"tag_name":"v1.3.1-amd-rc.3","prerelease":true,"assets":[{"name":"larp-v1.3.1-amd-rc.3-windows-amd-UPDATE.zip","size":1,"digest":"sha256:ee","browser_download_url":"https://u"},{"name":"larp-v1.3.1-amd-rc.3-windows-amd-FULL.zip","size":1,"digest":"sha256:aa","browser_download_url":"https://x"}]},
          {"tag_name":"v1.3.0","prerelease":false,"assets":[{"name":"larp-v1.3.0-amd-windows-amd-FULL.zip","size":1,"digest":"sha256:bb","browser_download_url":"https://y"}]}]"#;
        let r = parse_releases(json).unwrap();
        let (rel, asset) = latest(&r, &CNF_TESTE).unwrap();
        assert_eq!(rel.tag, "v1.3.1-amd-rc.3");
        assert_eq!(asset.name, "larp-v1.3.1-amd-rc.3-windows-amd-FULL.zip");
        assert_eq!(latest(&r, &CNF).unwrap().0.tag, "v1.3.0");
    }

    #[test]
    fn clancy_takes_the_windows_zip() {
        assert!((CLANCY.asset)("Clancy-1.8.3.zip"));
        assert!(!(CLANCY.asset)("Clancy-1.8.3-linux.zip"));
        assert!(!(CLANCY.asset)("Clancy-1.8.3.zip.sha256"));
    }

    #[test]
    fn minixs_takes_only_stable_exe() {
        assert!((MINIXS.asset)("MiniXS.exe"));
        assert!(!(MINIXS.asset)("MiniXS.exe.sha256"));
        let json = r#"[
          {"tag_name":"v2.2.0-rc.4","prerelease":true,"assets":[{"name":"MiniXS.exe","size":1,"digest":"sha256:aa","browser_download_url":"https://x"}]},
          {"tag_name":"v2.1.2","prerelease":false,"assets":[{"name":"MiniXS.exe","size":1,"digest":"sha256:bb","browser_download_url":"https://y"}]}]"#;
        assert_eq!(latest(&parse_releases(json).unwrap(), &MINIXS).unwrap().0.tag, "v2.1.2");
    }

    #[test]
    fn vodka_takes_the_zip_not_the_setup() {
        assert!((VODKA.asset)("vodka-win64.zip"));
        assert!(!(VODKA.asset)("VODKA-Setup.exe"));
        assert!(!(VODKA.asset)("SHA256SUMS.txt"));
    }

    #[test]
    fn none_without_matching_asset() {
        let json = r#"[{"tag_name":"v1","assets":[{"name":"other.zip","size":1,"browser_download_url":"https://x"}]}]"#;
        assert!(latest(&parse_releases(json).unwrap(), &LARP_AMD).is_none());
    }
}
