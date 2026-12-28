//! Local application preferences. Call all storage methods from a worker.
pub mod drafts;
use directories::ProjectDirs;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}
impl Appearance {
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Dark => true,
            Self::Light => false,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

pub const WIDTHS: std::ops::RangeInclusive<u16> = 176..=360;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub appearance: Appearance,
    pub sidebar_width: u16,
    pub sidebar_hidden: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            sidebar_hidden: false,
            sidebar_width: 224,
            appearance: Appearance::System,
        }
    }
}

pub struct Storage {
    config: PathBuf,
    data: PathBuf,
}

impl Storage {
    pub fn accounts_path(&self) -> PathBuf {
        self.data.join("github-v1.json")
    }
    pub fn recovery_dir(&self) -> PathBuf {
        self.data.join("recovery-v1")
    }
    pub fn discover() -> io::Result<Self> {
        let dirs = ProjectDirs::from("org", "fluxdesktop", "Flux")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no user directories"))?;
        Ok(Self {
            config: dirs.config_dir().into(),
            data: dirs.data_local_dir().into(),
        })
    }

    pub fn load(&self) -> io::Result<Preferences> {
        fs::create_dir_all(&self.data)?;
        let invalid =
            || io::Error::new(io::ErrorKind::InvalidData, "unsupported layout preferences");
        match fs::read_to_string(self.config.join("layout-v2")) {
            Ok(value) => {
                let mut fields = value.split_whitespace();
                let appearance = match fields.next() {
                    Some("System") => Appearance::System,
                    Some("Light") => Appearance::Light,
                    Some("Dark") => Appearance::Dark,
                    _ => return Err(invalid()),
                };
                let sidebar_width = fields
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v| WIDTHS.contains(v))
                    .ok_or_else(invalid)?;
                let sidebar_hidden = fields
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(invalid)?;
                if fields.next().is_some() {
                    return Err(invalid());
                }
                return Ok(Preferences {
                    appearance,
                    sidebar_width,
                    sidebar_hidden,
                });
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let value = match fs::read_to_string(self.config.join("sidebar-hidden")) {
            Ok(value) => value,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Preferences::default());
            }
            Err(error) => return Err(error),
        };
        let sidebar_hidden = value
            .trim()
            .parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Preferences {
            sidebar_hidden,
            ..Preferences::default()
        })
    }

    pub fn save(&self, preferences: Preferences) -> io::Result<()> {
        fs::create_dir_all(&self.config)?;
        let mut file = NamedTempFile::new_in(&self.config)?;
        if !WIDTHS.contains(&preferences.sidebar_width) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "sidebar width"));
        }
        writeln!(
            file,
            "{} {} {}",
            preferences.appearance.label(),
            preferences.sidebar_width,
            preferences.sidebar_hidden
        )?;
        file.persist(self.config.join("layout-v2"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_then_round_trips_both_states() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let storage = Storage {
            config: root.path().join("config"),
            data: root.path().join("data"),
        };
        assert_eq!(storage.load()?, Preferences::default());
        assert!(storage.data.is_dir());
        for sidebar_hidden in [true, false] {
            let prefs = Preferences {
                sidebar_hidden,
                ..Preferences::default()
            };
            storage.save(prefs)?;
            assert_eq!(storage.load()?, prefs);
        }
        Ok(())
    }

    #[test]
    fn malformed_setting_is_preserved() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let storage = Storage {
            config: root.path().into(),
            data: root.path().into(),
        };
        let file = root.path().join("sidebar-hidden");
        fs::write(&file, "unknown")?;
        assert_eq!(
            storage.load().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read_to_string(file)?, "unknown");
        Ok(())
    }

    #[test]
    fn migration_and_layout() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let storage = Storage {
            config: root.path().into(),
            data: root.path().into(),
        };
        fs::write(root.path().join("sidebar-hidden"), "true\n")?;
        let mut p = storage.load()?;
        assert!(p.sidebar_hidden);
        assert_eq!(p.appearance, Appearance::System);
        for appearance in [Appearance::Light, Appearance::Dark, Appearance::System] {
            p.appearance = appearance;
            p.sidebar_width = 303;
            storage.save(p)?;
            assert_eq!(storage.load()?, p);
        }
        fs::write(root.path().join("layout-v2"), "Dark 800 false")?;
        assert_eq!(
            storage.load().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        Ok(())
    }
    #[test]
    fn overrides_win() {
        for dark in [true, false] {
            assert_eq!(Appearance::System.dark(dark), dark);
            assert!(Appearance::Dark.dark(dark));
            assert!(!Appearance::Light.dark(dark));
        }
    }
}
pub mod branches;
pub mod registry;
impl Storage {
    pub fn isolated(data: PathBuf) -> Self {
        Self {
            config: data.clone(),
            data,
        }
    }
}
