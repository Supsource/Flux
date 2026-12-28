//! Local application preferences. Call all storage methods from a worker.
use directories::ProjectDirs;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub sidebar_hidden: bool,
}

pub struct Storage {
    config: PathBuf,
    data: PathBuf,
}

impl Storage {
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
        Ok(Preferences { sidebar_hidden })
    }

    pub fn save(&self, preferences: Preferences) -> io::Result<()> {
        fs::create_dir_all(&self.config)?;
        let mut file = NamedTempFile::new_in(&self.config)?;
        writeln!(file, "{}", preferences.sidebar_hidden)?;
        file.persist(self.config.join("sidebar-hidden"))?;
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
            let prefs = Preferences { sidebar_hidden };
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
}
