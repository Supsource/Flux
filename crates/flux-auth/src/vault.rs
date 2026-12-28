use super::*;
use zeroize::Zeroize;

#[derive(Serialize, Deserialize)]
pub(super) struct Grant {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    pub expires_in: Option<u64>,
    pub refresh_token_expires_in: Option<u64>,
    #[serde(default)]
    pub issued: u64,
}
impl Drop for Grant {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

pub(super) trait Vault {
    fn get(&self, id: u64) -> Result<Grant>;
    fn put(&self, id: u64, value: &Grant) -> Result<()>;
    fn delete(&self, id: u64) -> Result<()>;
}

pub(super) struct Native(pub String);
fn storage(e: keyring::Error) -> Error {
    match e {
        keyring::Error::NoEntry => Error::Missing,
        keyring::Error::NoStorageAccess(_) => Error::Locked,
        _ => Error::Storage,
    }
}
impl Native {
    fn entry(&self, id: u64) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.0, &format!("github-{id}")).map_err(storage)
    }
}
impl Vault for Native {
    fn get(&self, id: u64) -> Result<Grant> {
        let data = Zeroizing::new(self.entry(id)?.get_secret().map_err(storage)?);
        serde_json::from_slice(&data).map_err(|_| Error::Invalid)
    }
    fn put(&self, id: u64, value: &Grant) -> Result<()> {
        let data = Zeroizing::new(serde_json::to_vec(value).map_err(|_| Error::Invalid)?);
        self.entry(id)?.set_secret(&data).map_err(storage)
    }
    fn delete(&self, id: u64) -> Result<()> {
        match self.entry(id)?.delete_credential().map_err(storage) {
            Err(Error::Missing) => Ok(()),
            other => other,
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a live, unlocked OS credential store"]
fn native_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let v = Native(format!(
        "org.fluxdesktop.test.{}",
        dir.path().file_name().unwrap().to_string_lossy()
    ));
    assert!(matches!(v.get(1), Err(Error::Missing)));
    let mut grant = Grant {
        access_token: "synthetic".into(),
        refresh_token: String::new(),
        issued: 1,
        expires_in: None,
        refresh_token_expires_in: None,
    };
    v.put(1, &grant).unwrap();
    let first = v.get(1);
    grant.issued = 2;
    let replace = v.put(1, &grant);
    let next = v.get(1);
    v.delete(1).unwrap();
    assert_eq!(first.unwrap().issued, 1);
    replace.unwrap();
    assert_eq!(next.unwrap().issued, 2);
    assert!(matches!(v.get(1), Err(Error::Missing)));
}
