use std::path::PathBuf;
#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Settings {
    pub light: bool,
    pub panel_rgb: Option<[u8; 3]>,
    pub selection_rgb: Option<[u8; 3]>,
    pub hide_side: bool,
    pub hide_console: bool,
    pub repos: Vec<PathBuf>,
    pub shell: String,
    pub template: String,
}
pub fn file(name: &str) -> PathBuf {
    dirs::config_dir()
        .expect("user config directory")
        .join("gitglass")
        .join(name)
}
impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(file("settings.toml"))
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let f = file("settings.toml");
        std::fs::create_dir_all(f.parent().unwrap())?;
        std::fs::write(f, toml::to_string(self).map_err(std::io::Error::other)?)
    }
}
