//! What a contract promises: its commands with their arguments, and its topics. A module carries the definitions of the
//! contracts it provides in its package, under `contracts/`.

use crate::manifest::{good_name, Version};
use base::Value;

/// A contract in one version.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    /// Its name. All its commands and topics begin with it.
    pub name: String,
    /// Its version.
    pub version: Version,
    /// The whole file.
    pub json: Value,
}

impl Definition {
    /// Read a definition. `Err` says what is wrong in it.
    pub fn read(text: &str) -> Result<Definition, String> {
        let json = base::parse(text).map_err(|e| e.to_string())?;
        let name = json.at("contract").text().to_string();
        let version = Version::read(json.at("version").text()).ok_or(format!("{name}: version: expected \"1.0\""))?;
        if !good_name(&name) {
            return Err(format!("contract: '{name}' is no name"));
        }
        for (c, _) in json.at("commands").members().iter().chain(json.at("topics").members()) {
            if c.split('.').next() != Some(&name) || c.len() < name.len() + 2 {
                return Err(format!("{c}: has to begin with '{name}.'"));
            }
        }
        Ok(Definition { name, version, json })
    }

    /// The names of its commands.
    pub fn commands(&self) -> impl Iterator<Item = &str> {
        self.json.at("commands").members().iter().map(|(k, _)| k.as_str())
    }

    /// What someone who relies on `self` would miss in `new`. Within one major number nothing may be missing: commands
    /// and topics stay, arguments keep their type, and none becomes necessary that was not.
    pub fn misses(&self, new: &Definition) -> Vec<String> {
        let mut out = Vec::new();
        for (c, was) in self.json.at("commands").members() {
            let Some(is) = new.json.at("commands").find(c) else {
                out.push(format!("{c} is gone"));
                continue;
            };
            for (a, was) in was.at("args").members() {
                match is.at("args").find(a) {
                    None => out.push(format!("{c}: argument '{a}' is gone")),
                    Some(is) if is.at("type") != was.at("type") => out.push(format!("{c}: argument '{a}' was {}, is {}", was.at("type").text(), is.at("type").text())),
                    _ => {}
                }
            }
            for (a, is) in is.at("args").members() {
                if is.at("needed").bool() == Some(true) && was.at("args").at(a).at("needed").bool() != Some(true) {
                    out.push(format!("{c}: argument '{a}' is now necessary"));
                }
            }
        }
        for (t, _) in self.json.at("topics").members() {
            if new.json.at("topics").find(t).is_none() {
                out.push(format!("topic {t} is gone"));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_newer_minor_version_may_only_add() {
        let d = |t: &str| Definition::read(&format!(r#"{{"contract":"v","version":"1.0",{t}}}"#)).unwrap();
        let old = d(r#""commands":{"v.set":{"args":{"x":{"type":"int","needed":true}}}},"topics":{"v.level":""}"#);
        let more = d(r#""commands":{"v.set":{"args":{"x":{"type":"int","needed":true},"y":{"type":"int"}}},"v.get":{}},"topics":{"v.level":"","v.peak":""}"#);
        assert!(old.misses(&old).is_empty() && old.misses(&more).is_empty());
        assert_eq!(more.misses(&old).len(), 3);
        let worse = d(r#""commands":{"v.set":{"args":{"x":{"type":"num"},"z":{"type":"int","needed":true}}}}"#);
        assert_eq!(old.misses(&worse).len(), 3, "{:?}", old.misses(&worse));
        assert!(Definition::read(r#"{"contract":"v","version":"1.0","commands":{"w.set":{}}}"#).is_err());
    }
}
