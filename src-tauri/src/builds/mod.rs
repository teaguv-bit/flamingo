//! Adaptadores das builds. Cada build fala com o Flamingo só pelos arquivos e scripts que documenta.
//! O Flamingo só escolhe o console (Series S/X) e inicia: gráficos, FPS e modo de tela ficam no menu
//! de cada jogo (F10; F1 na Bogdy). Ele grava só correções que o menu não mostra.

pub mod bogdy;
pub mod clancy;
pub mod darner;
pub mod larp;
pub mod minixs;
pub mod revictory;
pub mod vodka;

use crate::controller::Escolha;
use crate::model::Preset;
use crate::session::SessionSummary;
use larp::LarpInstall;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Que tipo de build é (vem do catálogo, pelo id).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Larp,
    Cnf,
    Revictory,
    Darner,
    Bogdy,
    Clancy,
    MiniXs,
    Vodka,
}

impl Kind {
    /// Os botões de jogar: o mesmo para todas as builds.
    pub fn presets(self) -> &'static [Preset] {
        match self {
            Kind::Cnf => &[Preset::SeriesS, Preset::SeriesX, Preset::Pc],
            _ => &[Preset::SeriesS, Preset::SeriesX],
        }
    }
    /// Aviso mostrado na tela da build.
    pub fn aviso(self) -> Option<&'static str> {
        match self {
            Kind::Bogdy => Some(bogdy::AVISO),
            _ => None,
        }
    }
}

/// Uma build instalada no disco.
#[derive(Debug, Clone, PartialEq)]
pub enum Install {
    Larp(LarpInstall),
    /// CNF oficial AMD: mesmo formato do larp, regras próprias.
    Cnf(LarpInstall),
    Revictory(revictory::RevictoryInstall),
    Darner(darner::DarnerInstall),
    Bogdy(bogdy::BogdyInstall),
    Clancy(clancy::ClancyInstall),
    MiniXs(minixs::MiniXsInstall),
    Vodka(vodka::VodkaInstall),
}

/// Como iniciar o jogo: programa, argumentos, variáveis e para onde vai a saída.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchSpec {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, OsString)>,
    pub cwd: PathBuf,
    /// `Some` = stdout e stderr vão para este arquivo; `None` = stderr lido para mostrar o erro.
    pub log: Option<PathBuf>,
}

impl Install {
    pub fn detect(kind: Kind, root: &Path) -> Option<Install> {
        match kind {
            Kind::Larp => LarpInstall::detect(root).map(Install::Larp),
            Kind::Cnf => LarpInstall::detect(root).map(Install::Cnf),
            Kind::Revictory => revictory::RevictoryInstall::detect(root).map(Install::Revictory),
            Kind::Darner => darner::DarnerInstall::detect(root).map(Install::Darner),
            Kind::Bogdy => bogdy::BogdyInstall::detect(root).map(Install::Bogdy),
            Kind::Clancy => clancy::ClancyInstall::detect(root).map(Install::Clancy),
            Kind::MiniXs => minixs::MiniXsInstall::detect(root).map(Install::MiniXs),
            Kind::Vodka => vodka::VodkaInstall::detect(root).map(Install::Vodka),
        }
    }
    /// Os botões de jogar que essa build tem.
    pub fn presets(&self) -> &'static [Preset] {
        self.kind().presets()
    }
    pub fn kind(&self) -> Kind {
        match self {
            Install::Larp(_) => Kind::Larp,
            Install::Cnf(_) => Kind::Cnf,
            Install::Revictory(_) => Kind::Revictory,
            Install::Darner(_) => Kind::Darner,
            Install::Bogdy(_) => Kind::Bogdy,
            Install::Clancy(_) => Kind::Clancy,
            Install::MiniXs(_) => Kind::MiniXs,
            Install::Vodka(_) => Kind::Vodka,
        }
    }
    pub fn root(&self) -> &Path {
        match self {
            Install::Larp(l) | Install::Cnf(l) => &l.root,
            Install::Revictory(r) => &r.root,
            Install::Darner(r) => &r.root,
            Install::Bogdy(b) => &b.root,
            Install::Clancy(c) => &c.root,
            Install::MiniXs(m) => &m.root,
            Install::Vodka(v) => &v.root,
        }
    }
    pub fn version(&self) -> String {
        match self {
            Install::Larp(l) => l.version(),
            Install::Cnf(l) => self.installed_tag().map(|t| crate::github::display_version(&t)).unwrap_or_else(|| l.version()),
            Install::Revictory(r) => r.version(),
            Install::Darner(r) => r.version(),
            Install::Bogdy(b) => b.version(),
            Install::Clancy(c) => c.version(),
            Install::MiniXs(m) => m.version(),
            Install::Vodka(v) => v.version(),
        }
    }
    pub fn installed_tag(&self) -> Option<String> {
        crate::install::installed_tag(self.root())
    }
    /// Builds que guardam a pasta do jogo num arquivo próprio (larp: game-dir.txt).
    pub fn set_game_dir(&self, dir: &Path) -> io::Result<()> {
        match self {
            Install::Larp(l) | Install::Cnf(l) => l.set_game_dir(dir),
            // O ReVictory recebe o exe do jogo na linha de comando.
            // ReVictory e Darner recebem o jogo na linha de comando; a Bogdy, o script dela.
            Install::Revictory(_) | Install::Darner(_) | Install::Bogdy(_) | Install::Clancy(_) | Install::MiniXs(_) | Install::Vodka(_) => Ok(()),
        }
    }
    pub fn last_session(&self) -> SessionSummary {
        match self {
            Install::Larp(l) | Install::Cnf(l) => crate::session::last_session(&l.root),
            Install::Revictory(r) => crate::session::summarize_file(&r.log_path()),
            Install::Darner(r) => darner::newest_play_log(&r.logs_dir())
                .map(|p| crate::session::summarize_file(&p))
                .unwrap_or_default(),
            Install::Bogdy(b) => b.newest_log().map(|p| crate::session::summarize_file(&p)).unwrap_or_default(),
            Install::Clancy(c) => crate::session::summarize_file(&c.log_path()),
            Install::MiniXs(m) => crate::session::summarize_file(&m.log_path()),
            Install::Vodka(v) => crate::session::summarize_file(&v.log_path()),
        }
    }
    pub fn shaders_prontos(&self) -> bool {
        let cache = match self {
            // dstorage/images ficam mesmo sem shaders: o que conta são as pipelines.
            Install::Larp(l) | Install::Cnf(l) => l.root.join("cache").join("pipelines"),
            Install::Revictory(r) => r.home.join("cache"),
            Install::Darner(r) => r.home.join("cache"),
            Install::Bogdy(b) => b.cache_dir().join("pipelines"),
            Install::Clancy(c) => c.cache_dir().join("pipelines"),
            Install::MiniXs(m) => m.cache_dir().join("pipelines"),
            Install::Vodka(v) => v.cache_dir().join("pipelines"),
        };
        std::fs::read_dir(cache).map(|mut d| d.next().is_some()).unwrap_or(false)
    }
    pub fn saves_dir(&self) -> PathBuf {
        let data = match self {
            Install::Larp(l) | Install::Cnf(l) => l.root.join("data"),
            Install::Revictory(r) => r.data_dir(),
            Install::Darner(r) => r.home.join("data"),
            Install::Bogdy(b) => b.data_dir(),
            Install::Clancy(c) => c.data_dir(),
            Install::MiniXs(m) => m.data_dir(),
            Install::Vodka(v) => v.data_dir(),
        };
        data.join("7952987A").join("saves")
    }
    pub fn logs_dir(&self) -> PathBuf {
        match self {
            Install::Larp(l) | Install::Cnf(l) => l.root.join("logs"),
            Install::Revictory(r) => r.home.join("logs"),
            Install::Darner(r) => r.logs_dir(),
            Install::Bogdy(b) => b.logs_dir(),
            Install::Clancy(c) => c.logs_dir(),
            Install::MiniXs(m) => m.logs_dir(),
            Install::Vodka(v) => v.logs_dir(),
        }
    }
    /// Grava as correções da build e devolve como iniciar. `game` = pasta do jogo já validada.
    pub fn prepare(&self, preset: Preset, game: &Path, c: &Escolha) -> io::Result<LaunchSpec> {
        match self {
            Install::Larp(l) | Install::Cnf(l) => {
                // A CNF não leva nem as correções: o options.ini dela recusa `frame_rate = default`.
                match self {
                    Install::Larp(_) => {
                        l.apply()?;
                        l.usar_icones_larp(c.prompts)?;
                    }
                    _ => {
                        l.usar_perfil(preset == Preset::Pc)?;
                        l.usar_icones_cnf(c.prompts)?;
                    }
                }
                let (exe, args) = crate::launch::launch_command(&l.root, preset);
                Ok(LaunchSpec {
                    exe,
                    args: args.into_iter().map(OsString::from).collect(),
                    env: vec![],
                    cwd: l.root.clone(),
                    log: None,
                })
            }
            Install::Bogdy(b) => {
                b.apply()?;
                let (exe, args) = bogdy::launch_command(&b.root, preset, game);
                Ok(LaunchSpec { exe, args, env: vec![], cwd: b.root.clone(), log: None })
            }
            Install::Darner(r) => {
                let exe = r.root.join(darner::EXE);
                let (args, env) =
                    if darner::base_nova(&exe) { darner::run_args(preset, game, c) } else { (darner::args(preset, game, c), vec![]) };
                Ok(LaunchSpec {
                    exe,
                    args,
                    env,
                    cwd: r.root.clone(),
                    // A saída de console do darner.exe (o log de verdade ele mesmo grava em logs\).
                    log: Some(r.logs_dir().join("flamingo-saida.txt")),
                })
            }
            Install::Clancy(i) => Ok(LaunchSpec {
                exe: i.exe(),
                args: clancy::args(preset, game),
                env: clancy::plan_env(i, c),
                cwd: i.root.join("bin"),
                log: Some(i.log_path()),
            }),
            Install::MiniXs(m) => Ok(LaunchSpec {
                exe: m.root.join(minixs::EXE),
                args: minixs::args(preset, game),
                env: minixs::plan_env(m, c),
                cwd: m.root.clone(),
                log: Some(m.log_path()),
            }),
            Install::Vodka(v) => Ok(LaunchSpec {
                exe: v.root.join(vodka::EXE),
                args: vodka::args(preset, game),
                env: vodka::plan_env(v, c),
                cwd: v.root.clone(),
                log: Some(v.log_path()),
            }),
            Install::Revictory(r) => Ok(LaunchSpec {
                exe: r.root.join(revictory::EXE),
                args: revictory::args(preset, game),
                env: revictory::plan_env(&r.data_dir(), c),
                cwd: r.root.clone(),
                log: Some(r.log_path()),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_larp(dir: &Path) -> PathBuf {
        let root = dir.join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin/launch.ps1"), "x").unwrap();
        std::fs::write(root.join("BUILD.txt"), "built, tag v2026.12.06-amd-4.5.1, commit x\n").unwrap();
        root
    }

    #[test]
    fn detect_larp_by_kind() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path());
        let i = Install::detect(Kind::Larp, &root).unwrap();
        assert_eq!(i.root(), root.as_path());
        assert_eq!(i.version(), "4.5.1");
        assert_eq!(i.installed_tag().as_deref(), Some("v2026.12.06-amd-4.5.1"));
        assert_eq!(i.logs_dir(), root.join("logs"));
        assert!(!i.shaders_prontos());
        assert!(Install::detect(Kind::Larp, d.path()).is_none());
    }

    #[test]
    fn larp_shaders_ready_only_with_pipelines() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path());
        let i = Install::detect(Kind::Larp, &root).unwrap();
        // dstorage/images não são shaders: sem pipelines, a primeira partida ainda compila.
        std::fs::create_dir_all(root.join("cache/dstorage")).unwrap();
        std::fs::write(root.join("cache/dstorage/x"), "x").unwrap();
        assert!(!i.shaders_prontos());
        std::fs::create_dir_all(root.join("cache/pipelines")).unwrap();
        assert!(!i.shaders_prontos());
        std::fs::write(root.join("cache/pipelines/p"), "x").unwrap();
        assert!(i.shaders_prontos());
    }

    #[test]
    fn larp_prepare_is_the_old_launch() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path());
        let i = Install::detect(Kind::Larp, &root).unwrap();
        let spec = i.prepare(Preset::SeriesS, &d.path().join("game"), &Escolha::default()).unwrap();
        let (exe, args) = crate::launch::launch_command(&root, Preset::SeriesS);
        assert_eq!(spec.exe, exe);
        assert_eq!(spec.args, args.into_iter().map(OsString::from).collect::<Vec<_>>());
        assert!(spec.env.is_empty());
        assert_eq!(spec.cwd, root);
        assert_eq!(spec.log, None);
        let opts = std::fs::read_to_string(root.join("options.ini")).unwrap();
        assert!(opts.contains("xess_fg = off"), "{opts}");
    }

    #[test]
    fn revictory_prepare_leaves_settings_to_the_game_and_logs_to_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("revictory-3.6");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(revictory::EXE), "x").unwrap();
        let home = d.path().join("Local").join("revictory");
        let i = Install::Revictory(revictory::RevictoryInstall::detect_with_home(&root, home.clone()).unwrap());
        let spec = i.prepare(Preset::SeriesS, Path::new(r"C:\G"), &Escolha::default()).unwrap();
        assert!(!home.join("data/7952987A/settings.ini").exists());
        assert_eq!(spec.exe, root.join(revictory::EXE));
        assert_eq!(spec.cwd, root);
        assert_eq!(spec.log, Some(home.join("logs").join("launcher-output.txt")));
        assert_eq!(spec.args[1], OsString::from(r"C:\G\game_scarlett_master.exe"));
        assert!(spec.env.iter().any(|(k, v)| k == "LARP_DATA_DIR" && *v == home.join("data").into_os_string()));
        assert_eq!(i.logs_dir(), home.join("logs"));
        assert_eq!(i.version(), "3.6");
        i.set_game_dir(Path::new(r"C:\G")).unwrap(); // nada a gravar, sem erro
    }

    fn fake_cnf(dir: &Path) -> Install {
        let root = dir.join("cnf-1.2.3-amd.2");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin/launch.ps1"), "x").unwrap();
        std::fs::write(root.join("FLAMINGO-TAG.txt"), "v1.2.3-amd.2").unwrap();
        Install::detect(Kind::Cnf, &root).unwrap()
    }

    #[test]
    fn cnf_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let i = fake_cnf(d.path());
        std::fs::write(i.root().join("options.ini"), "frame_rate = 60\n").unwrap();
        let f10 = i.root().join("data/7952987A/settings.ini");
        std::fs::create_dir_all(f10.parent().unwrap()).unwrap();
        std::fs::write(&f10, "borderless = on\nframe_generation = 2x\n").unwrap();
        assert_eq!(i.version(), "1.2.3-amd.2");
        let spec = i.prepare(Preset::SeriesS, Path::new("g"), &Escolha::default()).unwrap();
        assert_eq!(spec.args.last(), Some(&OsString::from("-SeriesS")));
        assert_eq!(std::fs::read_to_string(i.root().join("options.ini")).unwrap(), "frame_rate = 60\n");
        assert_eq!(std::fs::read_to_string(&f10).unwrap(), "borderless = on\nframe_generation = 2x\n");
        assert!(!i.root().join("options.ini.flamingo-backup").exists());
        assert_eq!(i.kind().aviso(), None);
    }

    #[test]
    fn console_buttons_and_pc_only_on_cnf() {
        for k in [Kind::Larp, Kind::Revictory, Kind::Darner, Kind::Bogdy] {
            assert_eq!(k.presets(), &[Preset::SeriesS, Preset::SeriesX], "{k:?}");
        }
        assert_eq!(Kind::Cnf.presets(), &[Preset::SeriesS, Preset::SeriesX, Preset::Pc]);
    }

    #[test]
    fn cnf_pc_is_series_s_with_its_own_f10() {
        let d = tempfile::tempdir().unwrap();
        let i = fake_cnf(d.path());
        let ini = i.root().join("data/7952987A/settings.ini");
        std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
        std::fs::write(&ini, "frame_generation = off\n").unwrap();
        let spec = i.prepare(Preset::Pc, Path::new("g"), &Escolha::default()).unwrap();
        assert!(spec.args.iter().any(|a| a == "-SeriesS"));
        assert!(std::fs::read_to_string(&ini).unwrap().contains("frame_generation = 2x"));
        i.prepare(Preset::SeriesX, Path::new("g"), &Escolha::default()).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "frame_generation = off\n");
    }

    #[test]
    fn darner_prepare_passes_everything_on_the_command_line() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("darner-2026.12.04.01");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(darner::EXE), "x").unwrap();
        let home = d.path().join("darner-home");
        let i = Install::Darner(darner::DarnerInstall::detect_with_home(&root, home.clone()).unwrap());
        let spec = i.prepare(Preset::SeriesX, Path::new(r"C:\G"), &Escolha::default()).unwrap();
        assert_eq!(spec.exe, root.join(darner::EXE));
        assert_eq!(spec.args, darner::args(Preset::SeriesX, Path::new(r"C:\G"), &Escolha::default()));
        assert_eq!(spec.log, Some(home.join("logs").join("flamingo-saida.txt")));
        assert!(!home.join("darner-settings.txt").exists());
        assert_eq!(i.logs_dir(), home.join("logs"));
        std::fs::create_dir_all(home.join("logs")).unwrap();
        std::fs::write(home.join("logs/darner-play-20261205-1.log"), "T  INFO darner_gpu::host: 40.0 fps, 25 ms/frame (x), 2000 draws/frame
").unwrap();
        assert_eq!(i.last_session().fps_real, Some(40.0));
        assert_eq!(i.kind(), Kind::Darner);
    }

    #[test]
    fn bogdy_prepare_fixes_the_first_settings_and_uses_the_script() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("bogdy-1.3.0");
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join(bogdy::EXE), "x").unwrap();
        std::fs::write(bogdy::script(&root), "x").unwrap();
        assert!(Install::detect(Kind::Bogdy, &root).is_some());
        let home = d.path().join("VIctoryBogdy");
        let i = Install::Bogdy(bogdy::BogdyInstall::detect_with_home(&root, home.clone()).unwrap());
        let spec = i.prepare(Preset::SeriesS, Path::new(r"C:\G"), &Escolha::default()).unwrap();
        assert_eq!(spec.exe, bogdy::launch_command(&root, Preset::SeriesS, Path::new(r"C:\G")).0);
        assert_eq!(spec.log, None);
        let ini = std::fs::read_to_string(home.join("data/7952987A/settings.ini")).unwrap();
        assert!(ini.contains("resolution = default"), "{ini}");
        assert_eq!(i.saves_dir(), home.join("data/7952987A/saves"));
        assert_eq!(i.logs_dir(), home.join("amd-preload-v1/logs"));
        assert!(i.kind().aviso().is_some());
        assert!(!i.shaders_prontos());
        std::fs::create_dir_all(home.join("bogdy-cache/pipelines")).unwrap();
        std::fs::write(home.join("bogdy-cache/pipelines/created-pipelines.bin"), "x").unwrap();
        assert!(i.shaders_prontos());
        std::fs::create_dir_all(i.logs_dir()).unwrap();
        std::fs::write(
            i.logs_dir().join("20261208-090000-000-bbbb-runtime.log"),
            "2026-12-08T12:00:00.0Z  INFO bogdy_gpu::host: 24.0 fps, 41.6 ms/frame (x), 3000 draws/frame; dropped\n",
        )
        .unwrap();
        assert_eq!(i.last_session().fps_real, Some(24.0));
    }

    #[test]
    fn saves_dir_per_build() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path());
        assert_eq!(Install::detect(Kind::Larp, &root).unwrap().saves_dir(), root.join("data/7952987A/saves"));
        let r = d.path().join("rev");
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(r.join(revictory::EXE), "x").unwrap();
        let rev = Install::Revictory(revictory::RevictoryInstall::detect_with_home(&r, d.path().join("rh")).unwrap());
        assert_eq!(rev.saves_dir(), d.path().join("rh/data/7952987A/saves"));
        std::fs::write(r.join(darner::EXE), "x").unwrap();
        let dar = Install::Darner(darner::DarnerInstall::detect_with_home(&r, d.path().join("dh")).unwrap());
        assert_eq!(dar.saves_dir(), d.path().join("dh/data/7952987A/saves"));
    }

    #[test]
    fn larp_set_game_dir_writes_file() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path());
        Install::detect(Kind::Larp, &root).unwrap().set_game_dir(Path::new(r"C:\G")).unwrap();
        assert_eq!(LarpInstall::detect(&root).unwrap().game_dir(), Some(PathBuf::from(r"C:\G")));
    }
}
