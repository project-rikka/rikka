use std::path::PathBuf;
use std::process::ExitCode;

use rikka_settings::Catalog;

fn main() -> ExitCode {
    let Some(output) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: settings-catalog <output>");
        return ExitCode::FAILURE;
    };
    let written = catalog().and_then(|catalog| {
        std::fs::write(&output, catalog.to_json())
            .map_err(|error| format!("failed to write {}: {error}", output.display()))
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn catalog() -> Result<Catalog, String> {
    let parts: [Catalog; 17] = [
        animator_preferences::Preferences::schema().into(),
        video_editor_preferences::Preferences::schema().into(),
        ade_config::Config::schema().into(),
        browser_preferences::Preferences::schema().into(),
        discord_preferences::Preferences::schema().into(),
        files_config::Config::schema().into(),
        music_preferences::Preferences::schema().into(),
        notepad_preferences::Preferences::schema().into(),
        proton_config::Config::schema().into(),
        settings_backup::Config::schema().into(),
        social_translate::Preferences::schema().into(),
        youtube_preferences::Preferences::schema().into(),
        rikka_llm_accounts::Llm::schema().into(),
        rikka_session::shortcuts::schema().into(),
        rikka_settings::session::catalog().into(),
        rikka_terminal::Config::schema().into(),
        shell_emoji::Emoji::schema().into(),
    ];
    Catalog::merge(parts).map_err(|error| error.to_string())
}
