//! Starts `gdsuite lsp` for GDScript files: `gdsuite` on the `PATH`, or the
//! path set in Zed's settings:
//!
//! ```json
//! { "lsp": { "gdsuite": { "binary": { "path": "/path/to/gdsuite" } } } }
//! ```

use zed_extension_api::{self as zed, LanguageServerId, Result, settings::LspSettings};

struct Gdsuite;

impl zed::Extension for Gdsuite {
    fn new() -> Self {
        Gdsuite
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree("gdsuite", worktree)
            .ok()
            .and_then(|settings| settings.binary);
        let path = binary.as_ref().and_then(|b| b.path.clone());
        let command = path.or_else(|| worktree.which("gdsuite")).ok_or_else(|| {
            "gdsuite is not on the PATH: install it (https://q-rault.github.io/gdsuite/install), \
             or set lsp.gdsuite.binary.path in Zed's settings"
                .to_string()
        })?;
        Ok(zed::Command {
            command,
            args: vec!["lsp".into()],
            env: binary
                .and_then(|b| b.env)
                .map(|e| e.into_iter().collect())
                .unwrap_or_default(),
        })
    }
}

zed::register_extension!(Gdsuite);
